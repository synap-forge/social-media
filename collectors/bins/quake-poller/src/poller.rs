//! The polling loop: ask USGS for the summary feed about once a minute with a conditional request, and hand new and
//! revised earthquakes to the writer.

use crate::usgs::{self, Parsed};
use collector_runtime::{ConfigReader, ShutdownToken, Stats};
use cursor_store::CursorNotes;
use event_model::Timestamp;
use extractor::Extractor;
use fluss_writer::{Record, Writer};
use std::collections::HashMap;
use std::time::Duration;

pub const USER_AGENT: &str = "social-media-weather-demo/0.1 (public non-commercial demo)";

/// A quake that is no longer in the feed and whose origin is older than this is forgotten. One that is still in the
/// feed is never forgotten, however old (the day and week feeds list old events on every poll).
const FORGET_AFTER_MS: i64 = 6 * 3_600_000;

/// Settings of this binary. `FLUSS_*`, `DATA_DIR` and the rest are in the shared configuration.
#[derive(Debug, Clone)]
pub struct Settings {
    /// `FEED_URL`, default the "past hour" summary feed.
    pub url: String,
    /// `POLL_INTERVAL_SECONDS`; when unset the data file's `quake_poll_seconds` is used. At least 30.
    pub interval_override: Option<Duration>,
    /// `HTTP_TIMEOUT_SECONDS`, default 20.
    pub timeout: Duration,
    /// `RETRIES`: tries after the first failure within one poll, default 3.
    pub retries: u32,
    pub backoff_min: Duration,
    pub backoff_max: Duration,
}

impl Settings {
    pub fn read(r: &mut ConfigReader) -> Self {
        let interval = r.parse_min("POLL_INTERVAL_SECONDS", 0u64, 0);
        if interval != 0 && interval < 30 {
            r.problem("POLL_INTERVAL_SECONDS must be 0 (use the data file) or at least 30");
        }
        Self {
            url: r.text_or(
                "FEED_URL",
                "https://earthquake.usgs.gov/earthquakes/feed/v1.0/summary/all_hour.geojson",
            ),
            interval_override: (interval > 0).then(|| Duration::from_secs(interval)),
            timeout: Duration::from_secs(r.parse_min("HTTP_TIMEOUT_SECONDS", 20u64, 1)),
            retries: r.parse_or("RETRIES", 3u32),
            backoff_min: Duration::from_secs(5),
            backoff_max: Duration::from_secs(120),
        }
    }
}

/// The interval with up to 5 percent added or removed.
pub fn with_jitter(interval: Duration, seed_nanos: u32) -> Duration {
    let fraction = (seed_nanos % 2001) as f64 / 1000.0 - 1.0; // -1.0 ..= 1.0
    interval.mul_f64(1.0 + 0.05 * fraction)
}

#[derive(Debug)]
pub enum FetchError {
    Retryable(String),
    Fatal(String),
    Shutdown,
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FetchError::Retryable(why) => write!(f, "gave up after retries: {why}"),
            FetchError::Fatal(why) => write!(f, "not retried: {why}"),
            FetchError::Shutdown => f.write_str("stopped by shutdown"),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Fetched {
    /// 304: the feed has not changed since the `Last-Modified` we sent back.
    NotModified,
    Body {
        text: String,
        last_modified: Option<String>,
    },
}

/// One conditional GET with retries and a growing wait. 429, 5xx and network errors are retried.
pub async fn fetch(
    client: &reqwest::Client,
    s: &Settings,
    last_modified: Option<&str>,
    shutdown: &ShutdownToken,
) -> Result<Fetched, FetchError> {
    let mut backoff = s.backoff_min;
    let mut last = String::new();
    for attempt in 0..=s.retries {
        if attempt > 0 {
            tokio::select! {
                _ = tokio::time::sleep(backoff) => {}
                _ = shutdown.cancelled() => return Err(FetchError::Shutdown),
            }
            backoff = (backoff * 2).min(s.backoff_max);
        }
        let mut request = client.get(&s.url);
        if let Some(since) = last_modified {
            request = request.header(reqwest::header::IF_MODIFIED_SINCE, since);
        }
        let sent = tokio::select! {
            sent = request.send() => sent,
            _ = shutdown.cancelled() => return Err(FetchError::Shutdown),
        };
        match sent {
            Ok(resp) => {
                let status = resp.status();
                if status.as_u16() == 304 {
                    return Ok(Fetched::NotModified);
                }
                if status.is_success() {
                    let last_modified = resp
                        .headers()
                        .get(reqwest::header::LAST_MODIFIED)
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_string);
                    let read = tokio::select! {
                        read = resp.text() => read,
                        _ = shutdown.cancelled() => return Err(FetchError::Shutdown),
                    };
                    match read {
                        Ok(text) => {
                            return Ok(Fetched::Body {
                                text,
                                last_modified,
                            });
                        }
                        Err(e) => {
                            last = format!("reading the body: {e}");
                            continue;
                        }
                    }
                }
                if status.as_u16() == 429 || status.is_server_error() {
                    last = format!("HTTP {status}");
                    tracing::warn!(attempt, %status, "USGS answered with a status that is retried");
                    continue;
                }
                return Err(FetchError::Fatal(format!("HTTP {status}")));
            }
            Err(e) => {
                last = if e.is_timeout() {
                    "timeout".to_string()
                } else {
                    format!("request failed: {e}")
                };
                tracing::warn!(attempt, error = %last, "USGS request failed");
            }
        }
    }
    Err(FetchError::Retryable(last))
}

/// What the poller remembers between polls.
#[derive(Debug, Default)]
pub struct State {
    /// Quake id to (the `updated` time written last, origin time).
    seen: HashMap<String, (i64, i64)>,
    /// The `Last-Modified` of the last feed, sent back as `If-Modified-Since`.
    pub last_modified: Option<String>,
    /// After a restart: versions updated at or before this time were written by the run before it (milliseconds).
    floor: Option<i64>,
}

impl State {
    pub fn new(floor: Option<i64>) -> Self {
        State {
            floor,
            ..State::default()
        }
    }
}

/// What one feed did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub new: usize,
    pub revised: usize,
    pub unchanged: usize,
}

/// Sends the quakes that are new or have a newer `updated` than the one written before.
pub fn hand_over(
    parsed: Parsed,
    now: Timestamp,
    state: &mut State,
    writer: &Writer,
    notes: Option<&CursorNotes>,
) -> Counts {
    let mut counts = Counts::default();
    let present: std::collections::HashSet<String> = parsed
        .quakes
        .iter()
        .map(|q| q.quake_id.as_str().to_string())
        .collect();
    for q in parsed.quakes {
        let id = q.quake_id.as_str().to_string();
        let updated = q.updated_time.as_millis();
        let known = state.seen.get(&id).map(|(u, _)| *u);
        let send = match known {
            Some(u) if u >= updated => false,
            Some(_) => {
                counts.revised += 1;
                true
            }
            None if state.floor.is_some_and(|f| updated <= f) => false,
            None => {
                counts.new += 1;
                true
            }
        };
        state.seen.insert(
            id,
            (updated.max(known.unwrap_or(0)), q.event_time.as_millis()),
        );
        if send {
            if let Some(notes) = notes {
                notes.note(updated);
            }
            writer.try_send(Record::Quake(q));
        } else {
            counts.unchanged += 1;
        }
    }
    state.seen.retain(|id, (_, origin)| {
        present.contains(id) || now.as_millis() - *origin <= FORGET_AFTER_MS
    });
    counts
}

/// What one poll did.
#[derive(Debug, PartialEq, Eq)]
pub enum PollOutcome {
    NotModified,
    Read {
        features: usize,
        counts: Counts,
    },
    /// The answer could not be used; the next poll tries again.
    Failed,
}

/// One poll: conditional GET, parse, hand over.
#[allow(clippy::too_many_arguments)]
pub async fn poll_once(
    client: &reqwest::Client,
    s: &Settings,
    extractor: &Extractor<'_>,
    state: &mut State,
    writer: &Writer,
    stats: &Stats,
    notes: Option<&CursorNotes>,
    shutdown: &ShutdownToken,
) -> PollOutcome {
    match fetch(client, s, state.last_modified.as_deref(), shutdown).await {
        Ok(Fetched::NotModified) => {
            stats.success();
            PollOutcome::NotModified
        }
        Ok(Fetched::Body {
            text,
            last_modified,
        }) => {
            let now = Timestamp::now();
            match usgs::parse(&text, now, extractor) {
                Ok(parsed) => {
                    stats.success();
                    stats.read(parsed.features as u64);
                    // Only a feed that was read counts as seen, so a bad answer is asked for again unconditionally.
                    state.last_modified = last_modified;
                    let features = parsed.features;
                    if parsed.invalid > 0 {
                        tracing::warn!(invalid = parsed.invalid, "some features were left out");
                    }
                    let counts = hand_over(parsed, now, state, writer, notes);
                    PollOutcome::Read { features, counts }
                }
                Err(e) => {
                    tracing::error!(error = %e, "the answer could not be used");
                    PollOutcome::Failed
                }
            }
        }
        Err(FetchError::Shutdown) => PollOutcome::NotModified,
        Err(e) => {
            tracing::error!(error = %e, "the poll failed; the next one tries again");
            PollOutcome::Failed
        }
    }
}

/// Polls until shutdown: now, then after every interval (with jitter).
#[allow(clippy::too_many_arguments)]
pub async fn run(
    client: reqwest::Client,
    s: Settings,
    interval: Duration,
    extractor: &Extractor<'_>,
    mut state: State,
    writer: &Writer,
    stats: &Stats,
    notes: Option<CursorNotes>,
    shutdown: ShutdownToken,
) {
    loop {
        let started = std::time::Instant::now();
        let outcome = poll_once(
            &client,
            &s,
            extractor,
            &mut state,
            writer,
            stats,
            notes.as_ref(),
            &shutdown,
        )
        .await;
        match &outcome {
            PollOutcome::NotModified => tracing::debug!("the feed has not changed"),
            PollOutcome::Read { features, counts } => tracing::info!(
                features,
                new = counts.new,
                revised = counts.revised,
                unchanged = counts.unchanged,
                took_ms = started.elapsed().as_millis() as u64,
                "feed read"
            ),
            PollOutcome::Failed => {}
        }
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        tokio::select! {
            _ = tokio::time::sleep(with_jitter(interval, nanos)) => {}
            _ = shutdown.cancelled() => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use collector_runtime::Shutdown;
    use fluss_writer::{Config as WriterConfig, FakeSink};
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use watchlist::Data;

    fn data() -> Data {
        Data::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/data")).unwrap()
    }

    fn feed(id: &str, mag: f64, updated: i64) -> String {
        format!(
            r#"{{"type":"FeatureCollection","features":[{{"type":"Feature","id":"{id}","properties":{{"mag":{mag},"time":1000,"updated":{updated},"type":"earthquake","magType":"ml"}},"geometry":{{"type":"Point","coordinates":[-114.0,51.1,9.0]}}}}]}}"#
        )
    }

    fn settings(url: &str) -> Settings {
        Settings {
            url: url.to_string(),
            interval_override: None,
            timeout: Duration::from_secs(2),
            retries: 2,
            backoff_min: Duration::from_millis(10),
            backoff_max: Duration::from_millis(40),
        }
    }

    fn writer() -> (Writer, tokio::task::JoinHandle<()>, FakeSink) {
        let sink = FakeSink::new();
        let cfg = WriterConfig {
            flush_interval: Duration::from_millis(10),
            ..WriterConfig::default()
        };
        let (w, t) = Writer::spawn(sink.clone(), cfg);
        (w, t, sink)
    }

    fn client() -> reqwest::Client {
        reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap()
    }

    /// A feed server: answers with the body from `bodies` (the last one repeats), `Last-Modified` `lm`, and 304 when the
    /// request carries that `If-Modified-Since`. Counts requests and keeps the `If-Modified-Since` values it saw.
    async fn server(
        bodies: Vec<String>,
        lm: &'static str,
    ) -> (String, Arc<AtomicUsize>, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/feed.geojson", listener.local_addr().unwrap());
        let hits = Arc::new(AtomicUsize::new(0));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (h, sn) = (hits.clone(), seen.clone());
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    continue;
                };
                let n = h.fetch_add(1, Ordering::SeqCst);
                let (bodies, sn) = (bodies.clone(), sn.clone());
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let got = stream.read(&mut buf).await.unwrap_or(0);
                    let request = String::from_utf8_lossy(&buf[..got]).to_lowercase();
                    let ims = request
                        .lines()
                        .find_map(|l| l.strip_prefix("if-modified-since: "))
                        .map(str::to_string);
                    if let Some(v) = &ims {
                        sn.lock().unwrap().push(v.clone());
                    }
                    let resp = if ims.as_deref() == Some(&lm.to_lowercase()) {
                        "HTTP/1.1 304 Not Modified\r\nConnection: close\r\n\r\n".to_string()
                    } else {
                        let body = &bodies[n.min(bodies.len() - 1)];
                        format!(
                            "HTTP/1.1 200 OK\r\nLast-Modified: {lm}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        )
                    };
                    let _ = stream.write_all(resp.as_bytes()).await;
                    let _ = stream.shutdown().await;
                });
            }
        });
        (url, hits, seen)
    }

    const LM: &str = "Mon, 21 Dec 2026 17:47:00 GMT";

    #[tokio::test]
    async fn a_new_quake_is_written_once_and_the_unchanged_feed_costs_nothing() {
        let (url, hits, seen) = server(vec![feed("us1", 3.4, 2_000)], LM).await;
        let data = data();
        let ex = Extractor::new(&data);
        let (w, task, sink) = writer();
        let (_sd, token) = Shutdown::new();
        let stats = Stats::new("t", None);
        let mut state = State::new(None);
        let s = settings(&url);

        let first = poll_once(&client(), &s, &ex, &mut state, &w, &stats, None, &token).await;
        assert_eq!(
            first,
            PollOutcome::Read {
                features: 1,
                counts: Counts {
                    new: 1,
                    ..Default::default()
                }
            }
        );
        let second = poll_once(&client(), &s, &ex, &mut state, &w, &stats, None, &token).await;
        assert_eq!(second, PollOutcome::NotModified, "answered 304");
        assert_eq!(hits.load(Ordering::SeqCst), 2);
        assert_eq!(
            seen.lock().unwrap().len(),
            1,
            "the second request was conditional"
        );
        drop(w);
        task.await.unwrap();
        assert_eq!(sink.written().len(), 1);
    }

    #[tokio::test]
    async fn a_revision_is_written_again_and_a_repeat_is_not() {
        let data = data();
        let ex = Extractor::new(&data);
        let (w, task, sink) = writer();
        let mut state = State::new(None);
        let now = Timestamp::from_millis(10_000);
        let parse = |body: &str| usgs::parse(body, now, &ex).unwrap();

        let c1 = hand_over(parse(&feed("us1", 3.4, 2_000)), now, &mut state, &w, None);
        let c2 = hand_over(parse(&feed("us1", 3.4, 2_000)), now, &mut state, &w, None);
        let c3 = hand_over(parse(&feed("us1", 3.6, 3_000)), now, &mut state, &w, None);
        let c4 = hand_over(parse(&feed("us1", 3.4, 2_500)), now, &mut state, &w, None);
        assert_eq!((c1.new, c1.revised, c1.unchanged), (1, 0, 0));
        assert_eq!(
            (c2.new, c2.revised, c2.unchanged),
            (0, 0, 1),
            "the same version again"
        );
        assert_eq!(
            (c3.new, c3.revised, c3.unchanged),
            (0, 1, 0),
            "a newer version"
        );
        assert_eq!(
            (c4.new, c4.revised, c4.unchanged),
            (0, 0, 1),
            "an older version is ignored"
        );
        drop(w);
        task.await.unwrap();
        let magnitudes: Vec<_> = sink
            .written()
            .iter()
            .map(|r| match r {
                Record::Quake(q) => q.magnitude,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(magnitudes, [Some(3.4), Some(3.6)]);
    }

    #[tokio::test]
    async fn after_a_restart_versions_written_before_are_not_written_again() {
        let data = data();
        let ex = Extractor::new(&data);
        let (w, task, sink) = writer();
        let now = Timestamp::from_millis(10_000);
        // The run before wrote everything updated up to 2,500 (minus the overlap, the caller passes 2,500).
        let mut state = State::new(Some(2_500));
        let a = hand_over(
            usgs::parse(&feed("old1", 3.4, 2_000), now, &ex).unwrap(),
            now,
            &mut state,
            &w,
            None,
        );
        let b = hand_over(
            usgs::parse(&feed("new1", 3.4, 2_600), now, &ex).unwrap(),
            now,
            &mut state,
            &w,
            None,
        );
        assert_eq!((a.new, a.unchanged), (0, 1));
        assert_eq!((b.new, b.unchanged), (1, 0));
        drop(w);
        task.await.unwrap();
        assert_eq!(sink.written().len(), 1);
    }

    #[tokio::test]
    async fn the_cursor_follows_the_newest_written_version() {
        use cursor_store::{CursorKeeper, MemoryStore};
        let data = data();
        let ex = Extractor::new(&data);
        let (w, task, _sink) = writer();
        let (_keeper, notes) = CursorKeeper::new(MemoryStore::new(), "quakes").unwrap();
        let mut state = State::new(None);
        let now = Timestamp::from_millis(10_000);
        for (id, updated) in [("a", 2_000), ("b", 4_000), ("c", 3_000)] {
            hand_over(
                usgs::parse(&feed(id, 3.0, updated), now, &ex).unwrap(),
                now,
                &mut state,
                &w,
                Some(&notes),
            );
        }
        assert_eq!(notes.newest(), Some(4_000));
        drop(w);
        task.await.unwrap();
    }

    #[tokio::test]
    async fn a_server_error_is_retried_and_a_bad_answer_is_a_failed_poll_not_a_crash() {
        // Nothing listens: every try fails; the poll ends as Failed.
        let data = data();
        let ex = Extractor::new(&data);
        let (w, task, sink) = writer();
        let (_sd, token) = Shutdown::new();
        let stats = Stats::new("t", None);
        let mut state = State::new(None);
        let down = settings("http://127.0.0.1:1/feed.geojson");
        let out = poll_once(&client(), &down, &ex, &mut state, &w, &stats, None, &token).await;
        assert_eq!(out, PollOutcome::Failed);

        // A page that is not a feed.
        let (url, _, _) = server(vec!["<html>maintenance</html>".to_string()], LM).await;
        let out = poll_once(
            &client(),
            &settings(&url),
            &ex,
            &mut state,
            &w,
            &stats,
            None,
            &token,
        )
        .await;
        assert_eq!(out, PollOutcome::Failed);
        assert!(
            state.last_modified.is_none(),
            "a bad answer is not remembered as seen"
        );
        drop(w);
        task.await.unwrap();
        assert!(sink.written().is_empty());
    }

    #[tokio::test]
    async fn a_shutdown_ends_a_request_that_is_waiting_for_a_silent_server() {
        // A server that accepts the connection and never answers.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/feed.geojson", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((stream, _)) = listener.accept().await {
                held.push(stream);
            }
        });
        let (shutdown, token) = Shutdown::new();
        let mut s = settings(&url);
        s.timeout = Duration::from_secs(30);
        let slow = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap();
        let started = std::time::Instant::now();
        let task = tokio::spawn(async move { fetch(&slow, &s, None, &token).await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        shutdown.trigger();
        let result = tokio::time::timeout(Duration::from_secs(5), task)
            .await
            .expect("the fetch ends quickly after the shutdown")
            .unwrap();
        assert!(matches!(result, Err(FetchError::Shutdown)), "{result:?}");
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn the_jitter_stays_within_five_percent() {
        let base = Duration::from_secs(60);
        for nanos in [0u32, 1, 999, 1000, 1500, 2000, 123_456_789] {
            let j = with_jitter(base, nanos);
            assert!(
                j >= Duration::from_millis(57_000) && j <= Duration::from_millis(63_000),
                "{j:?}"
            );
        }
    }

    #[tokio::test]
    async fn an_old_quake_that_stays_in_the_feed_is_written_only_once() {
        // The day feed lists quakes from many hours ago on every poll; they must not be written again and again.
        let data = data();
        let ex = Extractor::new(&data);
        let (w, task, sink) = writer();
        let mut state = State::new(None);
        // The quake's origin time is 1,000 ms; "now" is a day later.
        let now = Timestamp::from_millis(1_000 + 24 * 3_600_000);
        let body = feed("old1", 3.4, 2_000);
        let first = hand_over(
            usgs::parse(&body, now, &ex).unwrap(),
            now,
            &mut state,
            &w,
            None,
        );
        let again = hand_over(
            usgs::parse(&body, now, &ex).unwrap(),
            now,
            &mut state,
            &w,
            None,
        );
        let third = hand_over(
            usgs::parse(&body, now, &ex).unwrap(),
            now,
            &mut state,
            &w,
            None,
        );
        assert_eq!((first.new, again.new, third.new), (1, 0, 0));
        assert_eq!((again.unchanged, third.unchanged), (1, 1));
        drop(w);
        task.await.unwrap();
        assert_eq!(sink.written().len(), 1);
    }

    #[test]
    fn old_quakes_are_forgotten() {
        let data = data();
        let ex = Extractor::new(&data);
        let mut state = State::new(None);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let (w, task, _sink) = writer();
            let early = Timestamp::from_millis(10_000);
            hand_over(
                usgs::parse(&feed("a", 3.0, 2_000), early, &ex).unwrap(),
                early,
                &mut state,
                &w,
                None,
            );
            assert_eq!(state.seen.len(), 1);
            // Seven hours after the origin time (1,000 ms) the entry is dropped.
            let late = Timestamp::from_millis(1_000 + 7 * 3_600_000);
            hand_over(Parsed::default(), late, &mut state, &w, None);
            assert!(state.seen.is_empty());
            drop(w);
            task.await.unwrap();
        });
    }
}
