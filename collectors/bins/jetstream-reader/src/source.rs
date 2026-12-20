//! The Jetstream WebSocket: connects, reads until it breaks, and reconnects with backoff.
//!
//! Every reconnect resumes `overlap` before the newest message seen, so a break loses nothing; the messages inside the
//! overlap arrive twice and give the same events twice (the `posts` log table has no key, so Flink counts distinct
//! events per window; see the runbook). When one instance fails, the next one in the list is tried.

use crate::handler::Handler;
use crate::message::POST_COLLECTION;
use collector_runtime::{ShutdownToken, Stats};
use cursor_store::CursorNotes;
use event_model::Timestamp;
use fluss_writer::Writer;
use futures_util::StreamExt;
use std::time::{Duration, Instant};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message as Frame;

pub const DEFAULT_INSTANCES: &[&str] = &[
    "wss://jetstream1.us-east.bsky.network/subscribe",
    "wss://jetstream2.us-east.bsky.network/subscribe",
    "wss://jetstream1.us-west.bsky.network/subscribe",
    "wss://jetstream2.us-west.bsky.network/subscribe",
];

#[derive(Debug, Clone)]
pub struct Settings {
    pub instances: Vec<String>,
    /// How far before the newest message a reconnect resumes, in microseconds.
    pub overlap_us: i64,
    /// No frame for this long means the connection is dead.
    pub idle_timeout: Duration,
    pub connect_timeout: Duration,
    pub backoff_min: Duration,
    pub backoff_max: Duration,
    /// A connection that lived this long counts as healthy and resets the backoff.
    pub healthy_after: Duration,
    pub summary_every: Duration,
}

impl Settings {
    pub fn url(&self, instance: usize, cursor: Option<i64>) -> String {
        let base = &self.instances[instance % self.instances.len()];
        let sep = if base.contains('?') { '&' } else { '?' };
        match cursor {
            Some(c) => format!("{base}{sep}wantedCollections={POST_COLLECTION}&cursor={c}"),
            None => format!("{base}{sep}wantedCollections={POST_COLLECTION}"),
        }
    }
}

/// The wait before attempt `attempt` (0 for the first): doubles up to `max`, with up to 20 percent jitter.
pub fn backoff(attempt: u32, min: Duration, max: Duration, seed_nanos: u32) -> Duration {
    let base = min
        .saturating_mul(1u32 << attempt.min(16))
        .min(max.max(min));
    let jitter = 1.0 + 0.2 * ((seed_nanos % 1001) as f64 / 1000.0);
    base.mul_f64(jitter)
}

fn nanos() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0)
}

#[derive(Debug, PartialEq, Eq)]
enum End {
    Shutdown,
    /// The connection broke after delivering this many frames.
    Broken {
        frames: u64,
    },
    CouldNotConnect,
}

pub async fn run(
    settings: &Settings,
    start_cursor: Option<i64>,
    handler: &mut Handler<'_>,
    writer: &Writer,
    stats: &Stats,
    notes: &CursorNotes,
    shutdown: ShutdownToken,
) {
    let mut instance = 0usize;
    let mut failures = 0u32;
    let mut first = true;
    loop {
        if shutdown.is_shutdown() {
            return;
        }
        // Resume before the newest message of this run; at the very start, before the saved cursor.
        let cursor = match notes.newest() {
            Some(newest) => Some(newest.saturating_sub(settings.overlap_us).max(0)),
            None => start_cursor,
        };
        let url = settings.url(instance, cursor);
        let host = host_of(&url);
        tracing::info!(instance = %host, cursor_us = ?cursor, reconnect = !first, "connecting to Jetstream");
        let started = Instant::now();
        let end = session(settings, &url, handler, writer, stats, notes, &shutdown).await;
        first = false;
        match end {
            End::Shutdown => return,
            End::Broken { frames } => {
                tracing::warn!(instance = %host, frames, "the Jetstream connection ended");
                if started.elapsed() >= settings.healthy_after || frames > 0 {
                    failures = 0;
                } else {
                    failures += 1;
                }
            }
            End::CouldNotConnect => failures += 1,
        }
        // The next attempt goes to the next instance: a failing one is not retried at once.
        instance += 1;
        let wait = backoff(
            failures,
            settings.backoff_min,
            settings.backoff_max,
            nanos(),
        );
        tracing::info!(
            wait_ms = wait.as_millis() as u64,
            failures,
            "waiting before reconnecting"
        );
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            _ = shutdown.cancelled() => return,
        }
    }
}

/// The host of a URL for logging; the query string (it holds the cursor) stays out of it.
fn host_of(url: &str) -> String {
    url.split("://")
        .nth(1)
        .and_then(|rest| rest.split(['/', '?']).next())
        .unwrap_or("?")
        .to_string()
}

async fn session(
    settings: &Settings,
    url: &str,
    handler: &mut Handler<'_>,
    writer: &Writer,
    stats: &Stats,
    notes: &CursorNotes,
    shutdown: &ShutdownToken,
) -> End {
    let connected = tokio::select! {
        r = tokio::time::timeout(settings.connect_timeout, connect_async(url)) => r,
        _ = shutdown.cancelled() => return End::Shutdown,
    };
    let mut socket = match connected {
        Ok(Ok((socket, _response))) => socket,
        Ok(Err(e)) => {
            tracing::warn!(error = %e, "cannot connect to Jetstream");
            return End::CouldNotConnect;
        }
        Err(_) => {
            tracing::warn!("connecting to Jetstream timed out");
            return End::CouldNotConnect;
        }
    };
    stats.set_ready();
    let mut frames = 0u64;
    let mut last_summary = Instant::now();
    let mut summarized = handler.counters.clone();
    loop {
        let next = tokio::select! {
            r = tokio::time::timeout(settings.idle_timeout, socket.next()) => r,
            _ = shutdown.cancelled() => return End::Shutdown,
        };
        match next {
            Err(_) => {
                tracing::warn!(
                    idle_seconds = settings.idle_timeout.as_secs(),
                    "no data from Jetstream"
                );
                return End::Broken { frames };
            }
            Ok(None) => return End::Broken { frames },
            Ok(Some(Err(e))) => {
                tracing::warn!(error = %e, "Jetstream read error");
                return End::Broken { frames };
            }
            Ok(Some(Ok(Frame::Text(raw)))) => {
                frames += 1;
                stats.read(1);
                stats.success();
                handler.handle(raw.as_str(), Timestamp::now(), writer, notes);
            }
            Ok(Some(Ok(Frame::Close(_)))) => return End::Broken { frames },
            // Pings are answered by the library; binary frames only appear with compression, which is off.
            Ok(Some(Ok(_))) => stats.success(),
        }
        if last_summary.elapsed() >= settings.summary_every {
            summary(handler, &summarized, last_summary.elapsed());
            summarized = handler.counters.clone();
            last_summary = Instant::now();
        }
    }
}

fn summary(handler: &Handler<'_>, before: &crate::handler::Counters, over: Duration) {
    let c = &handler.counters;
    let lag_ms = Timestamp::now().as_millis() - c.newest_time_us / 1_000;
    tracing::info!(
        seconds = over.as_secs(),
        messages = c.messages - before.messages,
        posts = c.posts - before.posts,
        matched = c.matched - before.matched,
        events = c.events - before.events,
        refused = c.refused - before.refused,
        malformed = c.malformed - before.malformed,
        empty = c.empty - before.empty,
        other_language = c.other_language - before.other_language,
        not_weather = c.not_weather - before.not_weather,
        no_place = c.no_place - before.no_place,
        lag_ms,
        "Jetstream summary"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handler::Handler;

    fn settings() -> Settings {
        Settings {
            instances: vec![
                "wss://a.example/subscribe".into(),
                "wss://b.example/subscribe".into(),
            ],
            overlap_us: 5_000_000,
            idle_timeout: Duration::from_secs(30),
            connect_timeout: Duration::from_secs(10),
            backoff_min: Duration::from_secs(1),
            backoff_max: Duration::from_secs(60),
            healthy_after: Duration::from_secs(30),
            summary_every: Duration::from_secs(60),
        }
    }

    use crate::handler::Counters;
    use collector_runtime::Shutdown;
    use cursor_store::{CursorKeeper, MemoryStore};
    use event_model::PostEvent;
    use extractor::Extractor;
    use fluss_writer::{Config as WriterConfig, FakeSink, Record};
    use futures_util::SinkExt;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};
    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_hdr_async;
    use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};
    use watchlist::Data;

    #[derive(Clone, Copy)]
    enum Ending {
        Close,
        Hold,
    }

    struct Script {
        frames: Vec<String>,
        ending: Ending,
    }

    fn script(frames: Vec<String>, ending: Ending) -> Script {
        Script { frames, ending }
    }

    /// A WebSocket server that plays one script per connection and records the requested paths.
    async fn mock(scripts: Vec<Script>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        tokio::spawn(async move {
            let mut scripts = scripts.into_iter();
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    return;
                };
                let seen = seen.clone();
                let script = scripts.next();
                tokio::spawn(async move {
                    let callback = |req: &Request, resp: Response| {
                        seen.lock().unwrap().push(req.uri().to_string());
                        Ok(resp)
                    };
                    let Ok(mut socket) = accept_hdr_async(stream, callback).await else {
                        return;
                    };
                    let Some(script) = script else {
                        tokio::time::sleep(Duration::from_secs(30)).await;
                        return;
                    };
                    for frame in script.frames {
                        if socket.send(Frame::Text(frame.into())).await.is_err() {
                            return;
                        }
                    }
                    match script.ending {
                        Ending::Close => {
                            let _ = socket.close(None).await;
                        }
                        Ending::Hold => tokio::time::sleep(Duration::from_secs(30)).await,
                    }
                });
            }
        });
        (format!("ws://{addr}/subscribe"), requests)
    }

    fn post(time_us: i64, text: &str, langs: &[&str]) -> String {
        serde_json::json!({
            "did": "did:plc:test", "time_us": time_us, "kind": "commit",
            "commit": {"operation": "create", "collection": "app.bsky.feed.post", "rkey": "k", "cid": "c",
                       "record": {"text": text, "langs": langs, "createdAt": "2026-12-20T00:00:00Z"}}
        })
        .to_string()
    }

    fn like(time_us: i64) -> String {
        serde_json::json!({
            "did": "did:plc:test", "time_us": time_us, "kind": "commit",
            "commit": {"operation": "create", "collection": "app.bsky.feed.like", "rkey": "k", "record": {"subject": "x"}}
        })
        .to_string()
    }

    fn data() -> Data {
        let dir: PathBuf = [env!("CARGO_MANIFEST_DIR"), "..", "..", "fixtures", "data"]
            .iter()
            .collect();
        Data::load(&dir).unwrap()
    }

    fn fast(instances: Vec<String>, idle: Duration) -> Settings {
        Settings {
            instances,
            overlap_us: 5_000_000,
            idle_timeout: idle,
            connect_timeout: Duration::from_secs(2),
            backoff_min: Duration::from_millis(30),
            backoff_max: Duration::from_millis(120),
            healthy_after: Duration::from_secs(30),
            summary_every: Duration::from_secs(60),
        }
    }

    struct Outcome {
        events: Vec<PostEvent>,
        counters: Counters,
        newest: Option<i64>,
    }

    /// Runs the reader against the given settings until the writer holds `want` events, then shuts it down.
    async fn drive(settings: Settings, start: Option<i64>, want: usize) -> Outcome {
        let data = data();
        let mut handler = Handler::new(Extractor::new(&data));
        let sink = FakeSink::new();
        let (writer, writer_task) = Writer::spawn(
            sink.clone(),
            WriterConfig {
                flush_interval: Duration::from_millis(20),
                ..WriterConfig::default()
            },
        );
        let (_keeper, notes) = CursorKeeper::new(MemoryStore::new(), "jetstream").unwrap();
        let stats = Stats::new("test", None);
        let (shutdown, token) = Shutdown::new();
        let started = Instant::now();
        let waiter = async {
            while sink.written().len() < want {
                assert!(started.elapsed() < Duration::from_secs(10), "timed out");
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            shutdown.trigger();
        };
        let run = run(
            &settings,
            start,
            &mut handler,
            &writer,
            &stats,
            &notes,
            token,
        );
        tokio::join!(run, waiter);
        drop(writer);
        writer_task.await.unwrap();
        let events = sink
            .written()
            .into_iter()
            .map(|r| match r {
                Record::Post(p) => p,
                other => panic!("{other:?}"),
            })
            .collect();
        Outcome {
            events,
            counters: handler.counters.clone(),
            newest: notes.newest(),
        }
    }

    const SNOW: &str = "Heavy snowfall in Halifax tonight, stay safe everyone";
    const T0: i64 = 1_700_000_100_000_000;

    #[tokio::test]
    async fn posts_about_a_tracked_place_become_events_and_the_rest_is_counted() {
        let (url, requests) = mock(vec![script(
            vec![
                like(T0 - 1),
                post(T0, SNOW, &["en"]),
                post(T0 + 1, "what a lovely cat", &["en"]),
                "oops".into(),
            ],
            Ending::Hold,
        )])
        .await;
        let out = drive(fast(vec![url], Duration::from_secs(5)), None, 1).await;
        assert_eq!(out.events.len(), 1);
        assert_eq!(out.events[0].place_id.to_string(), "6324729");
        assert_eq!(out.events[0].lang.as_str(), "en");
        assert_eq!(out.events[0].event_time.as_millis(), T0 / 1_000);
        let c = out.counters;
        assert_eq!((c.messages, c.posts, c.matched, c.malformed), (4, 2, 1, 1));
        assert_eq!(c.not_weather + c.other_language, 1, "{c:?}");
        assert_eq!(
            out.newest,
            Some(T0 + 1),
            "the cursor moves with every message"
        );
        let uris = requests.lock().unwrap().clone();
        assert_eq!(uris.len(), 1);
        assert!(
            uris[0].contains("wantedCollections=app.bsky.feed.post"),
            "{uris:?}"
        );
        assert!(!uris[0].contains("cursor="), "{uris:?}");
    }

    #[tokio::test]
    async fn the_saved_cursor_is_sent_on_the_first_connection() {
        let (url, requests) = mock(vec![script(vec![post(T0, SNOW, &["en"])], Ending::Hold)]).await;
        drive(fast(vec![url], Duration::from_secs(5)), Some(42), 1).await;
        assert!(requests.lock().unwrap()[0].contains("cursor=42"));
    }

    #[tokio::test]
    async fn after_a_break_it_reconnects_with_the_cursor_minus_the_overlap() {
        let (url, requests) = mock(vec![
            script(vec![post(T0, SNOW, &["en"])], Ending::Close),
            script(vec![post(T0 + 60_000_000, SNOW, &["en"])], Ending::Hold),
        ])
        .await;
        let out = drive(fast(vec![url], Duration::from_secs(5)), None, 2).await;
        assert_eq!(out.events.len(), 2);
        let uris = requests.lock().unwrap().clone();
        assert_eq!(uris.len(), 2, "{uris:?}");
        assert!(!uris[0].contains("cursor="));
        assert!(
            uris[1].contains(&format!("cursor={}", T0 - 5_000_000)),
            "{uris:?}"
        );
    }

    #[tokio::test]
    async fn a_dead_instance_is_skipped_for_the_next_one() {
        let (url, _) = mock(vec![script(vec![post(T0, SNOW, &["en"])], Ending::Hold)]).await;
        // Nothing listens on port 1.
        let settings = fast(
            vec!["ws://127.0.0.1:1/subscribe".into(), url],
            Duration::from_secs(5),
        );
        let out = drive(settings, None, 1).await;
        assert_eq!(out.events.len(), 1);
    }

    #[tokio::test]
    async fn a_silent_connection_is_dropped_and_retried() {
        let (url, requests) = mock(vec![
            script(vec![], Ending::Hold),
            script(vec![post(T0, SNOW, &["en"])], Ending::Hold),
        ])
        .await;
        let out = drive(fast(vec![url], Duration::from_millis(300)), None, 1).await;
        assert_eq!(out.events.len(), 1);
        assert_eq!(requests.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn shutdown_stops_a_reader_that_is_waiting_for_data() {
        let (url, _) = mock(vec![script(vec![], Ending::Hold)]).await;
        let data = data();
        let mut handler = Handler::new(Extractor::new(&data));
        let (writer, writer_task) = Writer::spawn(FakeSink::new(), WriterConfig::default());
        let (_keeper, notes) = CursorKeeper::new(MemoryStore::new(), "jetstream").unwrap();
        let stats = Stats::new("test", None);
        let (shutdown, token) = Shutdown::new();
        let settings = fast(vec![url], Duration::from_secs(60));
        let stopper = async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            shutdown.trigger();
        };
        let started = Instant::now();
        tokio::join!(
            run(
                &settings,
                None,
                &mut handler,
                &writer,
                &stats,
                &notes,
                token
            ),
            stopper
        );
        assert!(started.elapsed() < Duration::from_secs(3));
        drop(writer);
        writer_task.await.unwrap();
    }

    #[test]
    fn the_url_asks_for_posts_and_the_cursor() {
        let s = settings();
        assert_eq!(
            s.url(0, None),
            "wss://a.example/subscribe?wantedCollections=app.bsky.feed.post"
        );
        assert_eq!(
            s.url(1, Some(123)),
            "wss://b.example/subscribe?wantedCollections=app.bsky.feed.post&cursor=123"
        );
        assert!(
            s.url(2, None).starts_with("wss://a.example"),
            "wraps around"
        );
    }

    #[test]
    fn backoff_doubles_to_a_cap_with_bounded_jitter() {
        let (min, max) = (Duration::from_secs(1), Duration::from_secs(60));
        let waits: Vec<f64> = (0..9)
            .map(|n| backoff(n, min, max, 0).as_secs_f64())
            .collect();
        assert_eq!(waits, [1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 60.0, 60.0, 60.0]);
        let jittered = backoff(3, min, max, 1000).as_secs_f64();
        assert!((9.5..=9.7).contains(&jittered), "{jittered}");
        assert!(backoff(40, min, max, 0) <= max);
    }

    #[test]
    fn the_logged_host_has_no_cursor() {
        assert_eq!(
            host_of("wss://jetstream1.us-east.bsky.network/subscribe?wantedCollections=x&cursor=1"),
            "jetstream1.us-east.bsky.network"
        );
        assert_eq!(host_of("ws://127.0.0.1:9/subscribe"), "127.0.0.1:9");
    }
}
