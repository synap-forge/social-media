//! Where CAP files come from: AMQP notifications for new messages, an HTTP directory listing to catch up.
//!
//! A notification only names a file (`<time> <base url> <relative path>`); the file is fetched over HTTPS. The
//! functions here that parse notifications and listings are pure so they can be tested without a network.

use collector_runtime::ShutdownToken;
use event_model::Timestamp;
use futures_lite::StreamExt;
use lapin::options::{BasicConsumeOptions, QueueBindOptions, QueueDeclareOptions};
use lapin::types::{AMQPValue, FieldTable};
use lapin::{Connection, ConnectionProperties};
use std::time::Duration;
use tokio::sync::mpsc;

pub const USER_AGENT: &str = "social-media-weather-demo/0.1 (public non-commercial demo)";

/// Work for the pipeline.
#[derive(Debug, PartialEq)]
pub enum Job {
    /// Fetch and process one CAP file.
    File(String),
    /// Read the HTTP listing for everything sent since the given time (after a start or a reconnect).
    CatchUp { since: Timestamp },
}

/// The file named by a notification, or `None` if the notification is not one we trust.
///
/// Only `https` hosts under `weather.gc.ca` are accepted, so a bad notification cannot make us fetch anything else.
pub fn parse_notification(body: &str) -> Option<String> {
    let mut parts = body.split_whitespace();
    let (_time, base, path) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let host = base.strip_prefix("https://")?.trim_end_matches('/');
    if host.contains('/')
        || host.contains('@')
        || host.contains(':')
        || !(host == "weather.gc.ca" || host.ends_with(".weather.gc.ca"))
    {
        return None;
    }
    let path = path.trim_matches('/');
    if path.is_empty()
        || path.contains("..")
        || path.contains('?')
        || path.contains('#')
        || !path.ends_with(".cap")
    {
        return None;
    }
    Some(format!("https://{host}/{path}"))
}

/// The same file on another host, for when the one in the notification fails. `None` if it is already that host.
pub fn with_base(file_url: &str, base: &str) -> Option<String> {
    let rest = file_url.strip_prefix("https://")?;
    let path = &rest[rest.find('/')? + 1..];
    let candidate = format!("{}/{}", base.trim_end_matches('/'), path);
    (candidate != file_url).then_some(candidate)
}

/// Names linked from an Apache-style directory listing: no parent, sort links or absolute paths.
pub fn listing_links(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find("href=\"") {
        rest = &rest[at + 6..];
        let Some(end) = rest.find('"') else { break };
        let link = &rest[..end];
        if !link.is_empty()
            && !link.starts_with(['/', '?', '#'])
            && !link.starts_with("..")
            && !link.contains(':')
        {
            out.push(link.to_string());
        }
        rest = &rest[end..];
    }
    out
}

/// The `YYYYMMDDHHMM` minute in a CAP file name such as `T_WWCN16_C_CWHX_202612200342_2581612156.cap`.
pub fn file_minute(name: &str) -> Option<u64> {
    name.split('_')
        .find(|p| p.len() == 12 && p.bytes().all(|b| b.is_ascii_digit()))?
        .parse()
        .ok()
}

/// The time (UTC, to the minute) that a `YYYYMMDDHHMM` number from a file name stands for. `None` for an impossible one.
pub fn timestamp_of_minute(minute: u64) -> Option<Timestamp> {
    let (date, hour, min) = (minute / 10_000, (minute / 100) % 100, minute % 100);
    let (year, month, day) = ((date / 10_000) as i64, (date / 100) % 100, date % 100);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 {
        return None;
    }
    // Days since 1970-01-01 from a civil date (Howard Hinnant's algorithm, the inverse of `utc_parts`).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(Timestamp::from_millis(
        (days * 86_400 + hour as i64 * 3_600 + min as i64 * 60) * 1_000,
    ))
}

/// `(YYYYMMDD, HH, YYYYMMDDHHMM)` of a time, in UTC.
pub fn utc_parts(t: Timestamp) -> (u64, u64, u64) {
    let secs = t.as_millis().div_euclid(1000);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let (hour, minute) = (rem / 3600, rem % 3600 / 60);
    let date = (y * 10_000 + m * 100 + d) as u64;
    (
        date,
        hour as u64,
        date * 10_000 + (hour * 100 + minute) as u64,
    )
}

/// The dates (UTC, `YYYYMMDD`) from `since` to `now`, oldest first.
pub fn dates_between(since: Timestamp, now: Timestamp) -> Vec<u64> {
    let mut out = Vec::new();
    let mut t = since.as_millis();
    while t <= now.as_millis() + 86_400_000 {
        let date = utc_parts(Timestamp::from_millis(t)).0;
        if out.last() != Some(&date) {
            out.push(date);
        }
        if date >= utc_parts(now).0 {
            break;
        }
        t += 86_400_000;
    }
    out
}

/// A GET with retries; 429 and 5xx and network errors are retried, other statuses are not.
pub async fn get_text(
    client: &reqwest::Client,
    url: &str,
    retries: u32,
    backoff: Duration,
    shutdown: &ShutdownToken,
) -> Result<String, String> {
    let mut wait = backoff;
    let mut last = String::new();
    for attempt in 0..=retries {
        if attempt > 0 {
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = shutdown.cancelled() => return Err("stopped by shutdown".into()),
            }
            wait = (wait * 2).min(Duration::from_secs(60));
        }
        match client.get(url).send().await {
            Ok(resp) if resp.status().is_success() => match resp.text().await {
                Ok(text) => return Ok(text),
                Err(e) => last = format!("reading the body: {e}"),
            },
            Ok(resp) if resp.status().as_u16() == 429 || resp.status().is_server_error() => {
                last = format!("HTTP {}", resp.status())
            }
            Ok(resp) => return Err(format!("HTTP {}", resp.status())),
            Err(e) => {
                last = if e.is_timeout() {
                    "timeout".to_string()
                } else {
                    format!("request failed: {e}")
                }
            }
        }
    }
    Err(last)
}

/// Fetches a CAP file, then tries the fallback host if the first fails.
pub async fn get_cap(
    client: &reqwest::Client,
    file_url: &str,
    fallback_base: &str,
    retries: u32,
    backoff: Duration,
    shutdown: &ShutdownToken,
) -> Result<String, String> {
    match get_text(client, file_url, retries, backoff, shutdown).await {
        Ok(text) => Ok(text),
        Err(first) => match with_base(file_url, fallback_base) {
            Some(other) => get_text(client, &other, retries, backoff, shutdown)
                .await
                .map_err(|second| format!("{first}; fallback: {second}")),
            None => Err(first),
        },
    }
}

/// The files sent since `since`, oldest first, found through the directory listing under `listing_base`
/// (`.../today/alerts/cap/`): dates, then offices, then hours, then files.
pub async fn catch_up_files(
    client: &reqwest::Client,
    listing_base: &str,
    since: Timestamp,
    now: Timestamp,
    shutdown: &ShutdownToken,
) -> Result<Vec<String>, String> {
    let base = listing_base.trim_end_matches('/');
    let (_, _, since_minute) = utc_parts(since);
    let (since_date, since_hour, _) = utc_parts(since);
    let mut found: Vec<(u64, String)> = Vec::new();
    for date in dates_between(since, now) {
        let offices = get_text(
            client,
            &format!("{base}/{date}/"),
            2,
            Duration::from_secs(2),
            shutdown,
        )
        .await;
        let offices = match offices {
            Ok(text) => text,
            Err(e) if e.starts_with("HTTP 404") => continue, // a date without messages has no directory yet
            Err(e) => return Err(e),
        };
        for office in listing_links(&offices)
            .into_iter()
            .filter(|l| l.ends_with('/'))
        {
            let hours = get_text(
                client,
                &format!("{base}/{date}/{office}"),
                2,
                Duration::from_secs(2),
                shutdown,
            )
            .await?;
            for hour in listing_links(&hours)
                .into_iter()
                .filter(|l| l.ends_with('/'))
            {
                let h: u64 = hour.trim_end_matches('/').parse().unwrap_or(99);
                if date == since_date && h < since_hour {
                    continue;
                }
                let files = get_text(
                    client,
                    &format!("{base}/{date}/{office}{hour}"),
                    2,
                    Duration::from_secs(2),
                    shutdown,
                )
                .await?;
                for file in listing_links(&files)
                    .into_iter()
                    .filter(|l| l.ends_with(".cap"))
                {
                    if file_minute(&file).is_some_and(|m| m >= since_minute) {
                        found.push((
                            file_minute(&file).unwrap_or(0),
                            format!("{base}/{date}/{office}{hour}{file}"),
                        ));
                    }
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
    found.sort();
    Ok(found.into_iter().map(|(_, url)| url).collect())
}

/// Asks for a catch-up at start (everything since `first_since`) and then every `interval`, whether or not the broker
/// works. The listing is the safety net: it finds files the AMQP feed missed or never delivered. The tracker drops
/// repeats within one run; across a restart `first_since` (the saved cursor minus the overlap) limits them.
pub async fn catch_up_ticker(
    jobs: mpsc::Sender<Job>,
    shutdown: ShutdownToken,
    first_since: Timestamp,
    interval: Duration,
) {
    let mut since = first_since;
    loop {
        let started = Timestamp::now();
        if jobs.send(Job::CatchUp { since }).await.is_err() {
            return;
        }
        // The next round starts a little before this one began, so a file published during the round is not missed.
        since = Timestamp::from_millis(started.as_millis() - 5 * 60_000);
        tokio::select! {
            _ = tokio::time::sleep(interval) => {}
            _ = shutdown.cancelled() => return,
        }
    }
}

/// Settings of the AMQP connection.
#[derive(Debug, Clone)]
pub struct Amqp {
    pub uri: String,
    pub exchange: String,
    pub topic: String,
    pub queue: String,
}

/// Listens for notifications and sends the files to `jobs`. Reconnects until shutdown; after each reconnect it asks
/// for a catch-up from the last time a notification was seen, so a gap leaves no hole.
pub async fn listen(
    cfg: Amqp,
    jobs: mpsc::Sender<Job>,
    shutdown: ShutdownToken,
    on_connected: impl Fn(),
) {
    let mut wait = Duration::from_secs(1);
    let mut last_seen = Timestamp::now();
    let mut first = true;
    while !shutdown.is_shutdown() {
        match session(
            &cfg,
            &jobs,
            &shutdown,
            &mut last_seen,
            &mut first,
            &on_connected,
        )
        .await
        {
            Ok(()) => wait = Duration::from_secs(1),
            Err(e) => {
                tracing::warn!(error = %e, retry_in_s = wait.as_secs(), "the AMQP connection ended");
                tokio::select! {
                    _ = tokio::time::sleep(wait) => {}
                    _ = shutdown.cancelled() => return,
                }
                wait = (wait * 2).min(Duration::from_secs(60));
            }
        }
    }
}

async fn session(
    cfg: &Amqp,
    jobs: &mpsc::Sender<Job>,
    shutdown: &ShutdownToken,
    last_seen: &mut Timestamp,
    first: &mut bool,
    on_connected: &impl Fn(),
) -> Result<(), String> {
    let connection = tokio::time::timeout(
        Duration::from_secs(30),
        Connection::connect(&cfg.uri, ConnectionProperties::default()),
    )
    .await
    .map_err(|_| "connect timed out".to_string())?
    .map_err(|e| format!("connect: {e}"))?;
    let channel = connection
        .create_channel()
        .await
        .map_err(|e| format!("channel: {e}"))?;
    // The queue name identifies us to the operators; the server removes it 10 minutes after we disconnect.
    let mut args = FieldTable::default();
    args.insert("x-expires".into(), AMQPValue::LongUInt(600_000));
    channel
        .queue_declare(
            &cfg.queue,
            QueueDeclareOptions {
                durable: true,
                ..Default::default()
            },
            args,
        )
        .await
        .map_err(|e| format!("declare queue: {e}"))?;
    channel
        .queue_bind(
            &cfg.queue,
            &cfg.exchange,
            &cfg.topic,
            QueueBindOptions::default(),
            FieldTable::default(),
        )
        .await
        .map_err(|e| format!("bind queue: {e}"))?;
    let mut consumer = channel
        .basic_consume(
            &cfg.queue,
            "alerts-reader",
            BasicConsumeOptions {
                no_ack: true,
                ..Default::default()
            },
            FieldTable::default(),
        )
        .await
        .map_err(|e| format!("consume: {e}"))?;
    tracing::info!(reconnect = !*first, "AMQP connected and subscribed");
    on_connected();
    // After a reconnect, read what may have been missed while we were away (the start is covered by `catch_up_ticker`).
    if !*first {
        let since = Timestamp::from_millis(last_seen.as_millis() - 5 * 60_000);
        let _ = jobs.send(Job::CatchUp { since }).await;
    }
    *first = false;

    loop {
        tokio::select! {
            next = consumer.next() => match next {
                Some(Ok(delivery)) => {
                    *last_seen = Timestamp::now();
                    match parse_notification(&String::from_utf8_lossy(&delivery.data)) {
                        Some(file) => {
                            if jobs.try_send(Job::File(file)).is_err() {
                                tracing::error!("the work queue is full, a notification was dropped; the next catch-up recovers it");
                            }
                        }
                        None => tracing::warn!("ignored a notification that did not name a trusted CAP file"),
                    }
                }
                Some(Err(e)) => return Err(format!("delivery: {e}")),
                None => return Err("the consumer stream ended".to_string()),
            },
            _ = shutdown.cancelled() => {
                let _ = connection.close(200, "bye").await;
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "20261220034218.123 https://dd1.weather.gc.ca/ 20261220/WXO-DD/alerts/cap/20261220/CWHX/03/T_WWCN16_C_CWHX_202612200341_1822084182.cap";

    #[test]
    fn a_notification_becomes_the_file_address() {
        assert_eq!(
            parse_notification(NOTE).as_deref(),
            Some(
                "https://dd1.weather.gc.ca/20261220/WXO-DD/alerts/cap/20261220/CWHX/03/T_WWCN16_C_CWHX_202612200341_1822084182.cap"
            )
        );
        assert!(parse_notification("1 https://dd.weather.gc.ca a/b.cap").is_some());
    }

    #[test]
    fn untrusted_notifications_are_refused() {
        for bad in [
            "",
            "20261220034218.123",
            "t https://dd1.weather.gc.ca/",
            "t http://dd1.weather.gc.ca/ a/b.cap",
            "t https://evil.example.com/ a/b.cap",
            "t https://weather.gc.ca.evil.com/ a/b.cap",
            "t https://dd1.weather.gc.ca@evil.com/ a/b.cap",
            "t https://dd1.weather.gc.ca:8443/ a/b.cap",
            "t https://dd1.weather.gc.ca/x/ a/b.cap",
            "t https://dd1.weather.gc.ca/ ../etc/passwd.cap",
            "t https://dd1.weather.gc.ca/ a/b.xml",
            "t https://dd1.weather.gc.ca/ a/b.cap?x=1",
            "t https://dd1.weather.gc.ca/ a/b.cap extra",
        ] {
            assert_eq!(parse_notification(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_fallback_host_replaces_only_the_host() {
        let url = "https://dd1.weather.gc.ca/20261220/a/b.cap";
        assert_eq!(
            with_base(url, "https://dd.weather.gc.ca/").as_deref(),
            Some("https://dd.weather.gc.ca/20261220/a/b.cap")
        );
        assert_eq!(
            with_base(
                "https://dd.weather.gc.ca/x/y.cap",
                "https://dd.weather.gc.ca/"
            ),
            None
        );
    }

    #[test]
    fn listing_links_skip_parents_and_sort_links() {
        let html = r#"<a href="?C=N;O=D">Name</a><a href="/today/alerts/">Parent</a><a href="02/">02/</a><a href="T_WW_C_CWHX_202612200342_1.cap">x</a><a href="../">up</a><a href="https://x/">abs</a>"#;
        assert_eq!(
            listing_links(html),
            ["02/", "T_WW_C_CWHX_202612200342_1.cap"]
        );
        assert!(listing_links("no links").is_empty());
    }

    #[test]
    fn the_minute_comes_from_the_file_name() {
        assert_eq!(
            file_minute("T_WWCN16_C_CWHX_202612200342_2581612156.cap"),
            Some(202_612_200_342)
        );
        assert_eq!(file_minute("README.md"), None);
        assert_eq!(file_minute("T_X_1234.cap"), None);
    }

    #[test]
    fn a_file_minute_converts_to_a_time_and_back() {
        for t in [
            0i64,
            1_709_208_000_000, // 2024-02-29T12:00Z, a leap day
            1_797_710_040_000, // 2026-12-19T19:54Z
            4_102_444_740_000, // 2099-12-31T23:59Z
        ] {
            let (_, _, minute) = utc_parts(Timestamp::from_millis(t));
            assert_eq!(
                timestamp_of_minute(minute).unwrap().as_millis(),
                t,
                "{minute}"
            );
        }
        assert_eq!(timestamp_of_minute(202_613_011_200), None, "month 13");
        assert_eq!(timestamp_of_minute(202_612_192_460), None, "minute 60");
        assert_eq!(timestamp_of_minute(202_612_192_400), None, "hour 24");
        assert_eq!(timestamp_of_minute(202_612_000_000), None, "day 0");
    }

    #[test]
    fn utc_parts_and_dates_between() {
        let t = Timestamp::from_millis(1_797_710_083_000); // 2026-12-19T19:54:43Z
        assert_eq!(utc_parts(t), (20_261_219, 19, 202_612_191_954));
        assert_eq!(
            utc_parts(Timestamp::from_millis(0)),
            (19_700_101, 0, 197_001_010_000)
        );
        assert_eq!(
            utc_parts(Timestamp::from_millis(1_709_208_000_000)).0,
            20_240_229
        );
        let now = Timestamp::from_millis(t.as_millis() + 6 * 3_600_000); // 2026-12-20T01:54:43Z
        assert_eq!(dates_between(t, now), [20_261_219, 20_261_220]);
        assert_eq!(dates_between(t, t), [20_261_219]);
        assert_eq!(
            dates_between(Timestamp::from_millis(t.as_millis() - 3 * 86_400_000), t).len(),
            4
        );
    }
}
