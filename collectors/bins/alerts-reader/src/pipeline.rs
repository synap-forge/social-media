//! The worker: takes files one by one (notifications and catch-up in arrival order), parses them, tracks the alerts
//! and hands the events to the writer.

use crate::cap;
use crate::source::{self, Job};
use crate::tracker::{Outcome, Skip, Tracker};
use collector_runtime::{ShutdownToken, Stats};
use cursor_store::CursorNotes;
use event_model::Timestamp;
use fluss_writer::{Record, Writer};
use std::time::Duration;
use tokio::sync::mpsc;
use watchlist::Place;

#[derive(Clone)]
pub struct Settings {
    /// Host to try when the one named in a notification fails.
    pub fallback_base: String,
    /// `.../today/alerts/cap/`, the listing used for catch-up.
    pub listing_base: String,
    pub retries: u32,
    pub backoff: Duration,
    /// Called once after the first successful catch-up (the reader can then answer for the HTTP source).
    pub on_first_catch_up: std::sync::Arc<dyn Fn() + Send + Sync>,
}

pub struct Pipeline {
    pub client: reqwest::Client,
    pub settings: Settings,
    pub places: Vec<Place>,
    pub tracker: Tracker,
    /// Told the publication time (milliseconds) of every file handled, so a restart can catch up from there.
    pub notes: Option<CursorNotes>,
}

/// What one file did, for logging and tests.
#[derive(Debug, Default, PartialEq)]
pub struct FileReport {
    pub events: usize,
    pub dropped_places: usize,
    pub skipped: Option<Skip>,
    pub unreadable: bool,
}

impl Pipeline {
    pub fn new(client: reqwest::Client, settings: Settings, places: Vec<Place>) -> Self {
        Self {
            client,
            settings,
            places,
            tracker: Tracker::new(),
            notes: None,
        }
    }

    pub fn with_notes(mut self, notes: CursorNotes) -> Self {
        self.notes = Some(notes);
        self
    }

    /// Parses one message and sends its events. Never fails: a bad message is reported and skipped.
    pub fn process_body(
        &mut self,
        body: &str,
        writer: &Writer,
        ingest_time: Timestamp,
    ) -> FileReport {
        let parsed = match cap::parse(body) {
            Ok(cap) => cap,
            Err(e) => {
                tracing::warn!(error = %e, "a CAP message could not be read");
                return FileReport {
                    unreadable: true,
                    ..FileReport::default()
                };
            }
        };
        let places: Vec<&Place> = self.places.iter().collect();
        let Outcome {
            events,
            skipped,
            dropped_places,
        } = self.tracker.process(&parsed, &places, ingest_time);
        let count = events.len();
        for event in events {
            writer.try_send(Record::Alert(event));
        }
        FileReport {
            events: count,
            dropped_places,
            skipped,
            unreadable: false,
        }
    }

    async fn handle_file(
        &mut self,
        file_url: &str,
        writer: &Writer,
        stats: &Stats,
        shutdown: &ShutdownToken,
    ) {
        let body = match source::get_cap(
            &self.client,
            file_url,
            &self.settings.fallback_base,
            self.settings.retries,
            self.settings.backoff,
            shutdown,
        )
        .await
        {
            Ok(body) => body,
            Err(e) => {
                tracing::error!(error = %e, "a CAP file could not be fetched; the next catch-up tries again");
                return;
            }
        };
        let name = file_url.rsplit('/').next().unwrap_or("");
        let report = self.process_body(&body, writer, Timestamp::now());
        stats.read(1);
        if !report.unreadable {
            stats.success();
            // Only a file that was read counts as progress; the cursor keeps the newest publication time.
            if let (Some(notes), Some(at)) = (
                &self.notes,
                source::file_minute(name).and_then(source::timestamp_of_minute),
            ) {
                notes.note(at.as_millis());
            }
        }
        tracing::info!(
            cap_file = name,
            events = report.events,
            dropped_places = report.dropped_places,
            skipped = ?report.skipped,
            tracked_alerts = self.tracker.tracked_alerts(),
            "CAP message processed"
        );
    }

    /// Runs until shutdown or until the sender side is gone.
    pub async fn run(
        mut self,
        mut jobs: mpsc::Receiver<Job>,
        writer: &Writer,
        stats: &Stats,
        shutdown: ShutdownToken,
    ) {
        loop {
            let job = tokio::select! {
                job = jobs.recv() => job,
                _ = shutdown.cancelled() => return,
            };
            match job {
                None => return,
                Some(Job::File(url)) => self.handle_file(&url, writer, stats, &shutdown).await,
                Some(Job::CatchUp { since }) => {
                    match source::catch_up_files(
                        &self.client,
                        &self.settings.listing_base,
                        since,
                        Timestamp::now(),
                        &shutdown,
                    )
                    .await
                    {
                        Ok(files) => {
                            (self.settings.on_first_catch_up)();
                            tracing::info!(files = files.len(), "catching up");
                            for file in files {
                                if shutdown.is_shutdown() {
                                    return;
                                }
                                self.handle_file(&file, writer, stats, &shutdown).await;
                            }
                        }
                        Err(e) => {
                            tracing::error!(error = %e, "catch-up failed; the next reconnect tries again")
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use collector_runtime::Shutdown;
    use event_model::codes::PlaceId;
    use fluss_writer::{Config as WriterConfig, FakeSink};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const EARLY: &str = "T_WWCN16_C_CWHX_202612190318_1286816364.cap";

    fn fixture(name: &str) -> String {
        let p: PathBuf = [
            env!("CARGO_MANIFEST_DIR"),
            "..",
            "..",
            "fixtures",
            "cap",
            name,
        ]
        .iter()
        .collect();
        std::fs::read_to_string(p).unwrap()
    }

    /// A place inside the first usable area of the early winter storm message.
    fn place_in_fixture() -> Place {
        let cap = cap::parse(&fixture(EARLY)).unwrap();
        let (lat, lon) = cap
            .polygons
            .iter()
            .find_map(|ring| {
                let n = ring.len() as f64;
                let c = (
                    ring.iter().map(|p| p.0).sum::<f64>() / n,
                    ring.iter().map(|p| p.1).sum::<f64>() / n,
                );
                cap::contains(ring, c.0, c.1).then_some(c)
            })
            .unwrap();
        Place {
            id: PlaceId::new("test-place").unwrap(),
            name: "Test".into(),
            country: "CA".into(),
            admin_area: None,
            latitude: lat,
            longitude: lon,
            timezone: None,
            population: None,
            geonames_id: None,
        }
    }

    fn settings(base: &str) -> Settings {
        Settings {
            fallback_base: base.into(),
            listing_base: format!("{base}/today/alerts/cap/"),
            retries: 1,
            backoff: Duration::from_millis(10),
            on_first_catch_up: std::sync::Arc::new(|| {}),
        }
    }

    fn pipeline(base: &str) -> Pipeline {
        let client = reqwest::Client::builder()
            .user_agent(source::USER_AGENT)
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap();
        Pipeline::new(client, settings(base), vec![place_in_fixture()])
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

    /// Serves `routes` (path to body) over plain HTTP; unknown paths are 404.
    async fn mock(routes: Vec<(String, String)>) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = hits.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    continue;
                };
                counter.fetch_add(1, Ordering::SeqCst);
                let routes = routes.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let n = stream.read(&mut buf).await.unwrap_or(0);
                    let first = String::from_utf8_lossy(&buf[..n])
                        .lines()
                        .next()
                        .unwrap_or("")
                        .to_string();
                    let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
                    let (status, body) = routes
                        .iter()
                        .find(|(p, _)| *p == path)
                        .map_or((404, String::new()), |(_, b)| (200, b.clone()));
                    let resp = format!(
                        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                    let _ = stream.shutdown().await;
                });
            }
        });
        (base, hits)
    }

    #[tokio::test]
    async fn a_message_covering_a_watched_place_is_written_to_the_alert_tables() {
        let (w, task, sink) = writer();
        let mut p = pipeline("http://127.0.0.1:1");
        let report = p.process_body(&fixture(EARLY), &w, Timestamp::from_millis(9));
        drop(w);
        task.await.unwrap();
        assert_eq!(
            (report.events, report.skipped, report.unreadable),
            (1, None, false)
        );
        let written = sink.written();
        assert_eq!(written.len(), 1);
        let Record::Alert(a) = &written[0] else {
            panic!("{written:?}")
        };
        assert_eq!(
            (a.place_id.as_str(), a.event.as_str()),
            ("test-place", "winter storm")
        );
    }

    #[tokio::test]
    async fn garbage_and_repeats_write_nothing_and_do_not_stop_the_worker() {
        let (w, task, sink) = writer();
        let mut p = pipeline("http://127.0.0.1:1");
        assert!(
            p.process_body("<<<not a cap message", &w, Timestamp::from_millis(1))
                .unreadable
        );
        assert_eq!(
            p.process_body(&fixture(EARLY), &w, Timestamp::from_millis(2))
                .events,
            1
        );
        let again = p.process_body(&fixture(EARLY), &w, Timestamp::from_millis(3));
        assert_eq!((again.events, again.skipped), (0, Some(Skip::Duplicate)));
        drop(w);
        task.await.unwrap();
        assert_eq!(sink.written().len(), 1);
    }

    #[tokio::test]
    async fn the_worker_fetches_a_file_a_notification_named_and_survives_a_missing_one() {
        let (base, hits) = mock(vec![("/a/ok.cap".to_string(), fixture(EARLY))]).await;
        let (w, task, sink) = writer();
        let (_shutdown, token) = Shutdown::new();
        let (tx, rx) = mpsc::channel(10);
        let stats = Stats::new("t", None);
        let p = pipeline(&base);
        let worker = tokio::spawn({
            let stats = stats.clone();
            async move {
                p.run(rx, &w, &stats, token).await;
                drop(w);
            }
        });
        tx.send(Job::File(format!("{base}/a/missing.cap")))
            .await
            .unwrap();
        tx.send(Job::File(format!("{base}/a/ok.cap")))
            .await
            .unwrap();
        drop(tx);
        tokio::time::timeout(Duration::from_secs(10), worker)
            .await
            .expect("the worker ends when the queue closes")
            .unwrap();
        task.await.unwrap();
        assert_eq!(
            sink.written().len(),
            1,
            "the missing file is skipped, the next one is processed"
        );
        assert!(hits.load(Ordering::SeqCst) >= 2);
    }

    #[tokio::test]
    async fn catch_up_reads_the_listing_and_finds_the_file() {
        let now = Timestamp::now();
        let (date, hour, _) = source::utc_parts(now);
        let name = format!("T_WWCN16_C_CWHX_{date}{hour:02}00_1.cap");
        let day = format!("/today/alerts/cap/{date}/");
        let office = format!("{day}CWHX/");
        let hour_dir = format!("{office}{hour:02}/");
        let file_path = format!("{hour_dir}{name}");
        let (base, _) = mock(vec![
            (
                day,
                "<a href=\"/today/alerts/cap/\">Parent</a><a href=\"CWHX/\">CWHX/</a>".to_string(),
            ),
            (office, format!("<a href=\"{hour:02}/\">{hour:02}/</a>")),
            (hour_dir, format!("<a href=\"{name}\">{name}</a>")),
            (file_path, fixture(EARLY)),
        ])
        .await;
        let (_shutdown, token) = Shutdown::new();
        let files = source::catch_up_files(
            &pipeline(&base).client,
            &format!("{base}/today/alerts/cap/"),
            Timestamp::from_millis(now.as_millis() - 3_600_000),
            now,
            &token,
        )
        .await
        .unwrap();
        assert_eq!(files.len(), 1, "{files:?}");
        assert!(files[0].ends_with(&name));
    }

    #[tokio::test]
    async fn an_unreachable_listing_is_an_error_and_an_empty_day_is_not() {
        let (_shutdown, token) = Shutdown::new();
        let now = Timestamp::now();
        let since = Timestamp::from_millis(now.as_millis() - 3_600_000);
        let client = pipeline("http://127.0.0.1:1").client;
        let down = source::catch_up_files(
            &client,
            "http://127.0.0.1:1/today/alerts/cap/",
            since,
            now,
            &token,
        )
        .await;
        assert!(down.is_err(), "{down:?}");
        let (base, _) = mock(vec![]).await; // answers 404 for every path: a day without messages
        let empty = source::catch_up_files(
            &client,
            &format!("{base}/today/alerts/cap/"),
            since,
            now,
            &token,
        )
        .await;
        assert_eq!(empty, Ok(vec![]));
    }
    #[tokio::test]
    async fn the_publication_time_of_handled_files_is_noted_and_a_restart_reads_only_newer_files() {
        use cursor_store::{CursorKeeper, MemoryStore};
        // Two files of one day, 03:18 and 04:30 UTC, in the listing and as downloads.
        let older = "T_WWCN16_C_CWHX_202612190318_1.cap";
        let newer = "T_WWCN16_C_CWHX_202612190430_2.cap";
        let day = "/today/alerts/cap/20261219/";
        let (base, _) = mock(vec![
            (day.to_string(), "<a href=\"CWHX/\">CWHX/</a>".to_string()),
            (
                format!("{day}CWHX/"),
                "<a href=\"03/\">03/</a><a href=\"04/\">04/</a>".to_string(),
            ),
            (
                format!("{day}CWHX/03/"),
                format!("<a href=\"{older}\">{older}</a>"),
            ),
            (
                format!("{day}CWHX/04/"),
                format!("<a href=\"{newer}\">{newer}</a>"),
            ),
            (format!("{day}CWHX/03/{older}"), fixture(EARLY)),
            (format!("{day}CWHX/04/{newer}"), fixture(EARLY)),
        ])
        .await;
        let (_shutdown, token) = Shutdown::new();
        let listing = format!("{base}/today/alerts/cap/");
        let at = |m| source::timestamp_of_minute(m).unwrap();

        // Run 1: the whole window. Both files are handled; the cursor ends at the newer file's time.
        let (keeper, notes) = CursorKeeper::new(MemoryStore::new(), "alerts").unwrap();
        let (w, task, _sink) = writer();
        let mut first = pipeline(&base).with_notes(notes.clone());
        let stats = Stats::new("t", None);
        let files = source::catch_up_files(
            &first.client,
            &listing,
            at(202_612_190_300),
            at(202_612_190_500),
            &token,
        )
        .await
        .unwrap();
        assert_eq!(files.len(), 2, "{files:?}");
        for file in &files {
            first.handle_file(file, &w, &stats, &token).await;
        }
        drop(w);
        task.await.unwrap();
        assert_eq!(
            notes.newest(),
            Some(at(202_612_190_430).as_millis()),
            "the newest publication time is kept"
        );
        drop(keeper);

        // Run 2 (a restart): the catch-up starts at the saved time minus a 10-minute overlap and finds only the newer file.
        let since = crate::catch_up_start(
            Some(cursor_store::Cursor {
                value: notes.newest().unwrap(),
                updated_at: Timestamp::from_millis(0),
            }),
            at(202_612_190_500),
            Duration::from_secs(6 * 3600),
            Duration::from_secs(10 * 60),
        );
        assert_eq!(since, at(202_612_190_420));
        let again = source::catch_up_files(
            &pipeline(&base).client,
            &listing,
            since,
            at(202_612_190_500),
            &token,
        )
        .await
        .unwrap();
        assert_eq!(
            again.len(),
            1,
            "only the file inside the overlap: {again:?}"
        );
        assert!(again[0].ends_with(newer));
    }
}
