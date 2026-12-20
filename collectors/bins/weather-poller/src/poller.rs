//! The polling loop: ask Open-Meteo for every tracked place in batches, map the answer, hand new observations to the writer.

use crate::open_meteo::{self, ParseError};
use collector_runtime::{ConfigReader, ShutdownToken, Stats};
use event_model::codes::PlaceId;
use event_model::{ObservationEvent, Timestamp};
use fluss_writer::{Record, Writer};
use std::collections::HashMap;
use std::time::Duration;
use watchlist::Place;

pub const USER_AGENT: &str = "social-media-weather-demo/0.1 (public non-commercial demo)";

/// Settings of this binary. `FLUSS_*`, `DATA_DIR` and the rest are in the shared configuration.
#[derive(Debug, Clone)]
pub struct Settings {
    /// `OPEN_METEO_URL`, default the public forecast endpoint.
    pub url: String,
    /// `POLL_INTERVAL_SECONDS`; when unset the data file's `weather_poll_seconds` is used.
    pub interval_override: Option<Duration>,
    /// `BATCH_SIZE`: places per request, default 100.
    pub batch: usize,
    /// `MAX_CALLS_PER_DAY`: refuse to start if the plan would use more, default 8000 (the free limit is 10,000).
    pub max_calls_per_day: u64,
    /// `HTTP_TIMEOUT_SECONDS`, default 20.
    pub timeout: Duration,
    /// `RETRIES`: tries after the first failure within one cycle, default 3.
    pub retries: u32,
    pub backoff_min: Duration,
    pub backoff_max: Duration,
    /// Pause between two batches of one cycle.
    pub batch_pause: Duration,
}

impl Settings {
    pub fn read(r: &mut ConfigReader) -> Self {
        let interval = r.parse_min("POLL_INTERVAL_SECONDS", 0u64, 0);
        Self {
            url: r.text_or("OPEN_METEO_URL", "https://api.open-meteo.com/v1/forecast"),
            interval_override: (interval > 0).then(|| Duration::from_secs(interval)),
            batch: r.parse_min("BATCH_SIZE", 100usize, 1),
            max_calls_per_day: r.parse_min("MAX_CALLS_PER_DAY", 8_000u64, 1),
            timeout: Duration::from_secs(r.parse_min("HTTP_TIMEOUT_SECONDS", 20u64, 1)),
            retries: r.parse_or("RETRIES", 3u32),
            backoff_min: Duration::from_secs(5),
            backoff_max: Duration::from_secs(300),
            batch_pause: Duration::from_secs(1),
        }
    }
}

/// API calls per day for `places` polled every `interval`. Each place in a request counts as one call.
pub fn calls_per_day(places: usize, interval: Duration) -> u64 {
    let polls = (86_400.0 / interval.as_secs_f64().max(1.0)).ceil() as u64;
    polls * places as u64
}

/// Checks the plan against the budget. Returns the daily call count if it fits.
pub fn check_budget(
    places: usize,
    interval: Duration,
    max_calls_per_day: u64,
) -> Result<u64, String> {
    let calls = calls_per_day(places, interval);
    if calls > max_calls_per_day {
        let max_places = max_calls_per_day / (86_400.0 / interval.as_secs_f64()).ceil() as u64;
        return Err(format!(
            "{places} places every {} s would use {calls} API calls a day, above the limit of {max_calls_per_day}. \
             Track at most {max_places} places at this interval, or poll less often (POLL_INTERVAL_SECONDS).",
            interval.as_secs()
        ));
    }
    Ok(calls)
}

/// The interval with up to 10 percent added or removed, so several instances do not hit the API together.
pub fn with_jitter(interval: Duration, seed_nanos: u32) -> Duration {
    let fraction = (seed_nanos % 2001) as f64 / 1000.0 - 1.0; // -1.0 ..= 1.0
    interval.mul_f64(1.0 + 0.1 * fraction)
}

#[derive(Debug)]
pub enum FetchError {
    /// Connection problem, timeout, or a status worth retrying.
    Retryable(String),
    /// A status that will not get better by waiting (400, 404, ...).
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

/// One GET with retries and a growing wait. 429 and 5xx and network errors are retried; other statuses are not.
pub async fn fetch(
    client: &reqwest::Client,
    url: &str,
    s: &Settings,
    shutdown: &ShutdownToken,
) -> Result<(String, Option<f64>), FetchError> {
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
        match client.get(url).send().await {
            Ok(resp) => {
                let status = resp.status();
                let cost = resp
                    .headers()
                    .get("x-ratelimit-cost")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<f64>().ok());
                if status.is_success() {
                    return match resp.text().await {
                        Ok(body) => Ok((body, cost)),
                        Err(e) => {
                            last = format!("reading the body: {e}");
                            continue;
                        }
                    };
                }
                if status.as_u16() == 429 || status.is_server_error() {
                    last = format!("HTTP {status}");
                    tracing::warn!(attempt, %status, "Open-Meteo answered with a status that is retried");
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
                tracing::warn!(attempt, error = %last, "Open-Meteo request failed");
            }
        }
    }
    Err(FetchError::Retryable(last))
}

/// What one cycle did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CycleReport {
    pub requests: u32,
    pub api_cost: u64,
    pub received: u64,
    pub new: u64,
    pub unchanged: u64,
    pub dropped: u64,
    pub failed_batches: u32,
}

/// Polls every place once. A failed batch is counted and skipped; the next cycle tries again.
pub async fn run_cycle(
    client: &reqwest::Client,
    s: &Settings,
    places: &[&Place],
    writer: &Writer,
    stats: &Stats,
    last_seen: &mut HashMap<PlaceId, Timestamp>,
    shutdown: &ShutdownToken,
) -> CycleReport {
    let mut report = CycleReport::default();
    for (n, batch) in places.chunks(s.batch).enumerate() {
        if shutdown.is_shutdown() {
            break;
        }
        if n > 0 {
            tokio::select! {
                _ = tokio::time::sleep(s.batch_pause) => {}
                _ = shutdown.cancelled() => break,
            }
        }
        report.requests += 1;
        let url = open_meteo::build_url(&s.url, batch);
        let (body, cost) = match fetch(client, &url, s, shutdown).await {
            Ok(ok) => ok,
            Err(FetchError::Shutdown) => break,
            Err(e) => {
                report.failed_batches += 1;
                tracing::error!(places = batch.len(), error = %e, "batch failed, will try again next cycle");
                continue;
            }
        };
        report.api_cost += cost.map_or(batch.len() as u64, |c| c.round() as u64);
        match open_meteo::parse(&body, batch, Timestamp::now()) {
            Ok(parsed) => {
                stats.success();
                stats.read(parsed.observations.len() as u64);
                report.received += parsed.observations.len() as u64;
                if parsed.missing > 0 || parsed.implausible > 0 {
                    tracing::warn!(
                        missing = parsed.missing,
                        implausible = parsed.implausible,
                        "some values were left out"
                    );
                }
                for o in parsed.observations {
                    if hand_over(o, writer, last_seen) {
                        report.new += 1;
                    } else {
                        report.unchanged += 1;
                    }
                }
            }
            Err(
                e @ (ParseError::Api(_)
                | ParseError::Malformed(_)
                | ParseError::CountMismatch { .. }
                | ParseError::WrongLocation { .. }),
            ) => {
                report.failed_batches += 1;
                tracing::error!(places = batch.len(), error = %e, "the answer could not be used");
            }
        }
    }
    report.dropped = writer.metrics().dropped;
    report
}

/// Sends the observation unless we already have one for the same time. Returns true if it was new.
fn hand_over(
    o: ObservationEvent,
    writer: &Writer,
    last_seen: &mut HashMap<PlaceId, Timestamp>,
) -> bool {
    if last_seen
        .get(&o.place_id)
        .is_some_and(|seen| *seen >= o.observed_at)
    {
        return false;
    }
    last_seen.insert(o.place_id.clone(), o.observed_at);
    writer.try_send(Record::Observation(o));
    true
}

/// Polls until shutdown: now, then after every interval (with jitter).
pub async fn run(
    client: reqwest::Client,
    s: Settings,
    interval: Duration,
    places: Vec<&Place>,
    writer: &Writer,
    stats: &Stats,
    shutdown: ShutdownToken,
) {
    let mut last_seen = HashMap::new();
    loop {
        let started = std::time::Instant::now();
        let r = run_cycle(
            &client,
            &s,
            &places,
            writer,
            stats,
            &mut last_seen,
            &shutdown,
        )
        .await;
        tracing::info!(
            requests = r.requests,
            api_cost = r.api_cost,
            received = r.received,
            new = r.new,
            unchanged = r.unchanged,
            failed_batches = r.failed_batches,
            took_ms = started.elapsed().as_millis() as u64,
            "poll cycle finished"
        );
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
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use watchlist::Data;

    fn data() -> Data {
        Data::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/data")).unwrap()
    }

    fn fixture() -> String {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/open-meteo/forecast-11-places.json");
        std::fs::read_to_string(p).unwrap()
    }

    fn settings(url: &str) -> Settings {
        Settings {
            url: url.to_string(),
            interval_override: None,
            batch: 100,
            max_calls_per_day: 8_000,
            timeout: Duration::from_secs(2),
            retries: 3,
            backoff_min: Duration::from_millis(10),
            backoff_max: Duration::from_millis(40),
            batch_pause: Duration::from_millis(1),
        }
    }

    /// A tiny HTTP server: answers each request with the next entry of `script` (status, body); the last one repeats.
    async fn mock(script: Vec<(u16, String)>) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1/forecast", listener.local_addr().unwrap());
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = hits.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    continue;
                };
                let n = counter.fetch_add(1, Ordering::SeqCst);
                let (status, body) = script[n.min(script.len() - 1)].clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let _ = stream.read(&mut buf).await;
                    let reason = if status == 200 { "OK" } else { "Error" };
                    let resp = format!(
                        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nX-RateLimit-Cost: 11.0\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                    let _ = stream.shutdown().await;
                });
            }
        });
        (url, hits)
    }

    fn client() -> reqwest::Client {
        reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap()
    }

    async fn cycle(
        url: &str,
        last_seen: &mut HashMap<PlaceId, Timestamp>,
        writer: &Writer,
    ) -> CycleReport {
        let d = data();
        let places: Vec<&Place> = d.places.iter().collect();
        let (_s, token) = Shutdown::new();
        let stats = Stats::new("test", None);
        run_cycle(
            &client(),
            &settings(url),
            &places,
            writer,
            &stats,
            last_seen,
            &token,
        )
        .await
    }

    fn quick_writer() -> (Writer, tokio::task::JoinHandle<()>, FakeSink) {
        let sink = FakeSink::new();
        let cfg = WriterConfig {
            flush_interval: Duration::from_millis(10),
            ..WriterConfig::default()
        };
        let (w, t) = Writer::spawn(sink.clone(), cfg);
        (w, t, sink)
    }

    #[tokio::test]
    async fn a_cycle_writes_one_observation_per_place() {
        let (url, hits) = mock(vec![(200, fixture())]).await;
        let (writer, task, sink) = quick_writer();
        let report = cycle(&url, &mut HashMap::new(), &writer).await;
        drop(writer);
        task.await.unwrap();
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "all 11 places in one request"
        );
        assert_eq!(
            (
                report.requests,
                report.received,
                report.new,
                report.unchanged,
                report.failed_batches
            ),
            (1, 11, 11, 0, 0)
        );
        assert_eq!(report.api_cost, 11);
        let rows = sink.written();
        assert_eq!(rows.len(), 11);
        assert!(rows.iter().all(|r| matches!(r, Record::Observation(_))));
    }

    #[tokio::test]
    async fn the_same_observation_time_is_not_written_twice() {
        let (url, _) = mock(vec![(200, fixture())]).await;
        let (writer, task, sink) = quick_writer();
        let mut seen = HashMap::new();
        let first = cycle(&url, &mut seen, &writer).await;
        let second = cycle(&url, &mut seen, &writer).await;
        drop(writer);
        task.await.unwrap();
        assert_eq!((first.new, second.new, second.unchanged), (11, 0, 11));
        assert_eq!(sink.written().len(), 11);
    }

    #[tokio::test]
    async fn server_errors_are_retried_and_then_succeed() {
        let (url, hits) = mock(vec![
            (500, "{}".into()),
            (429, "{}".into()),
            (200, fixture()),
        ])
        .await;
        let (writer, task, sink) = quick_writer();
        let report = cycle(&url, &mut HashMap::new(), &writer).await;
        drop(writer);
        task.await.unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 3);
        assert_eq!((report.new, report.failed_batches), (11, 0));
        assert_eq!(sink.written().len(), 11);
    }

    #[tokio::test]
    async fn a_batch_that_keeps_failing_is_counted_and_the_cycle_ends() {
        let (url, hits) = mock(vec![(503, "{}".into())]).await;
        let (writer, task, sink) = quick_writer();
        let report = cycle(&url, &mut HashMap::new(), &writer).await;
        drop(writer);
        task.await.unwrap();
        assert_eq!(
            hits.load(Ordering::SeqCst),
            4,
            "the first try and three retries"
        );
        assert_eq!((report.failed_batches, report.new), (1, 0));
        assert!(sink.written().is_empty());
    }

    #[tokio::test]
    async fn a_client_error_is_not_retried() {
        let (url, hits) = mock(vec![(400, r#"{"error":true,"reason":"bad"}"#.into())]).await;
        let (writer, task, _sink) = quick_writer();
        let report = cycle(&url, &mut HashMap::new(), &writer).await;
        drop(writer);
        task.await.unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        assert_eq!(report.failed_batches, 1);
    }

    #[tokio::test]
    async fn an_error_body_with_status_200_is_a_failed_batch_not_a_crash() {
        let (url, _) = mock(vec![(
            200,
            r#"{"error":true,"reason":"Daily API request limit exceeded."}"#.into(),
        )])
        .await;
        let (writer, task, sink) = quick_writer();
        let report = cycle(&url, &mut HashMap::new(), &writer).await;
        drop(writer);
        task.await.unwrap();
        assert_eq!((report.failed_batches, report.new), (1, 0));
        assert!(sink.written().is_empty());
    }

    #[tokio::test]
    async fn batches_are_split_by_batch_size() {
        let d = data();
        let places: Vec<&Place> = d.places.iter().collect();
        let (url, hits) = mock(vec![(200, "[]".into())]).await; // a wrong count: each batch fails, but is requested
        let (writer, task, _sink) = quick_writer();
        let mut s = settings(&url);
        s.batch = 4;
        let (_sd, token) = Shutdown::new();
        let r = run_cycle(
            &client(),
            &s,
            &places,
            &writer,
            &Stats::new("t", None),
            &mut HashMap::new(),
            &token,
        )
        .await;
        drop(writer);
        task.await.unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 3, "11 places in batches of 4");
        assert_eq!((r.requests, r.failed_batches), (3, 3));
    }

    #[tokio::test]
    async fn shutdown_stops_a_retrying_fetch() {
        let (url, _) = mock(vec![(503, "{}".into())]).await;
        let (shutdown, token) = Shutdown::new();
        let mut s = settings(&url);
        s.backoff_min = Duration::from_secs(30);
        let task = tokio::spawn(async move { fetch(&client(), &url, &s, &token).await });
        tokio::time::sleep(Duration::from_millis(200)).await;
        shutdown.trigger();
        let r = tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .expect("returns at once")
            .unwrap();
        assert!(matches!(r, Err(FetchError::Shutdown)));
    }

    #[test]
    fn the_budget_counts_places_times_polls() {
        assert_eq!(calls_per_day(11, Duration::from_secs(900)), 1_056);
        assert_eq!(calls_per_day(100, Duration::from_secs(900)), 9_600);
        assert_eq!(calls_per_day(300, Duration::from_secs(1800)), 14_400);
        assert!(check_budget(11, Duration::from_secs(900), 8_000).is_ok());
        let e = check_budget(300, Duration::from_secs(900), 8_000).unwrap_err();
        assert!(
            e.contains("28800 API calls a day") && e.contains("at most 83 places"),
            "{e}"
        );
    }

    #[test]
    fn jitter_stays_within_ten_percent() {
        let base = Duration::from_secs(900);
        for nanos in [0, 1, 500, 1000, 1500, 2000, 123_456_789] {
            let j = with_jitter(base, nanos);
            assert!(
                j >= base.mul_f64(0.9) && j <= base.mul_f64(1.1),
                "{nanos}: {j:?}"
            );
        }
        assert_eq!(with_jitter(base, 1000), base);
    }

    #[test]
    fn settings_have_defaults_and_reject_bad_values() {
        let mut r = ConfigReader::from_pairs([("X", "y")]);
        let s = Settings::read(&mut r);
        r.finish().unwrap();
        assert_eq!((s.batch, s.max_calls_per_day, s.retries), (100, 8_000, 3));
        assert!(s.interval_override.is_none());
        let mut r =
            ConfigReader::from_pairs([("POLL_INTERVAL_SECONDS", "600"), ("BATCH_SIZE", "0")]);
        let s = Settings::read(&mut r);
        assert_eq!(s.interval_override, Some(Duration::from_secs(600)));
        assert!(r.finish().is_err());
    }
}
