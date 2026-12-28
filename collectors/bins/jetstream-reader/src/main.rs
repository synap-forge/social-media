//! Bluesky Jetstream reader: every post and every deletion, written to the `bsky_*` tables. It does no matching.
//!
//! Authors and posts are stored only as keyed fingerprints, and mentions and links are cut from the text; see
//! `message.rs`. Needs `FINGERPRINT_KEY`.

mod handler;
mod message;
mod source;

use collector_runtime::{ConfigReader, Runtime};
use cursor_store::{CursorKeeper, CursorNotes, CursorStore, FileStore, FlussStore, MemoryStore};
use event_model::Timestamp;
use fluss_writer::{FlussSink, Writer};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

const CURSOR_SOURCE: &str = "jetstream";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StoreKind {
    Fluss,
    File,
    None,
}

struct Settings {
    source: source::Settings,
    /// A saved cursor older than this is ignored and the reader starts from now (microseconds).
    max_cursor_age_us: i64,
    store: StoreKind,
    state_dir: PathBuf,
    save_every: Duration,
    parser: message::Parser,
}

fn read_settings(r: &mut ConfigReader) -> Settings {
    let instances: Vec<String> = match r.optional("JETSTREAM_URLS") {
        Some(list) => list
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        None => source::DEFAULT_INSTANCES
            .iter()
            .map(|s| s.to_string())
            .collect(),
    };
    for url in &instances {
        if !(url.starts_with("wss://") || url.starts_with("ws://")) {
            r.problem(format!(
                "JETSTREAM_URLS: {url:?} must start with wss:// or ws://"
            ));
        }
    }
    if instances.is_empty() {
        r.problem("JETSTREAM_URLS has no address");
    }
    let store = match r.text_or("CURSOR_STORE", "fluss").as_str() {
        "fluss" => StoreKind::Fluss,
        "file" => StoreKind::File,
        "none" => StoreKind::None,
        other => {
            r.problem(format!(
                "CURSOR_STORE {other:?} must be fluss, file or none"
            ));
            StoreKind::None
        }
    };
    let parser = r
        .optional("FINGERPRINT_KEY")
        .as_deref()
        .and_then(message::Parser::new);
    if parser.is_none() {
        r.problem("FINGERPRINT_KEY is required, with at least 32 characters");
    }
    let secs = |v: u64| Duration::from_secs(v);
    Settings {
        source: source::Settings {
            instances,
            overlap_us: r.parse_min("CURSOR_OVERLAP_SECONDS", 5i64, 0) * 1_000_000,
            idle_timeout: secs(r.parse_min("IDLE_TIMEOUT_SECONDS", 30u64, 1)),
            connect_timeout: secs(r.parse_min("CONNECT_TIMEOUT_SECONDS", 15u64, 1)),
            backoff_min: secs(r.parse_min("BACKOFF_MIN_SECONDS", 1u64, 1)),
            backoff_max: secs(r.parse_min("BACKOFF_MAX_SECONDS", 60u64, 1)),
            healthy_after: secs(30),
            summary_every: secs(r.parse_min("SUMMARY_SECONDS", 60u64, 1)),
        },
        max_cursor_age_us: r.parse_min("CURSOR_MAX_AGE_MINUTES", 360i64, 1) * 60_000_000,
        store,
        state_dir: PathBuf::from(r.text_or("STATE_DIR", "state")),
        save_every: secs(r.parse_min("CURSOR_SAVE_SECONDS", 5u64, 1)),
        // A problem was recorded above when there is no parser, so these settings are never used then.
        parser: parser.unwrap_or_else(message::Parser::unusable),
    }
}

/// Where to resume: the saved cursor minus the overlap, unless it is older than `max_age_us`.
///
/// Jetstream replays everything it still holds after an old cursor, many times faster than real time, and a demo that
/// shows "now" gains nothing from a day-old backlog. A cursor from the future (a clock jump) is ignored too.
fn resume_point(
    saved: Option<cursor_store::Cursor>,
    now_us: i64,
    overlap_us: i64,
    max_age_us: i64,
) -> Option<i64> {
    let fresh = saved.filter(|c| c.value <= now_us && now_us - c.value <= max_age_us);
    cursor_store::resume_from(fresh, overlap_us)
}

/// Loads the saved cursor, keeps saving the newest one until shutdown. Returns the value to resume at.
async fn start_keeper<S: CursorStore + 'static>(
    store: S,
    overlap_us: i64,
    max_age_us: i64,
    save_every: Duration,
    token: collector_runtime::ShutdownToken,
) -> Result<(Option<i64>, CursorNotes, tokio::task::JoinHandle<()>), cursor_store::StoreError> {
    let (keeper, notes) = CursorKeeper::new(store, CURSOR_SOURCE)?;
    let saved = keeper.load().await;
    let now_us = Timestamp::now().as_millis() * 1_000;
    let resume = resume_point(saved, now_us, overlap_us, max_age_us);
    match (saved, resume) {
        (Some(c), Some(at)) => {
            tracing::info!(
                cursor_us = c.value,
                resume_us = at,
                "resuming from the saved cursor"
            )
        }
        (Some(c), None) => tracing::warn!(
            cursor_us = c.value,
            age_minutes = (now_us - c.value) / 60_000_000,
            "the saved cursor is too old or invalid; reading from now (the gap is not filled)"
        ),
        (None, _) => tracing::info!("no saved cursor; reading from now"),
    }
    let task = tokio::spawn(keeper.run(save_every, token));
    Ok((resume, notes, task))
}

#[tokio::main]
async fn main() -> ExitCode {
    let (rt, settings) = match Runtime::start("jetstream-reader", read_settings).await {
        Ok(started) => started,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    tracing::info!(
        instances = settings.source.instances.len(),
        cursor_store = ?settings.store,
        "starting"
    );

    let (writer, writer_task) = Writer::spawn(
        FlussSink::new(
            rt.config.fluss_bootstrap.clone(),
            rt.config.fluss_database.clone(),
        ),
        rt.config.writer_config(),
    );
    rt.stats.attach_writer(writer.metrics_reader());

    let overlap = settings.source.overlap_us;
    let max_age = settings.max_cursor_age_us;
    let token = rt.shutdown_token.clone();
    let started = match settings.store {
        StoreKind::Fluss => {
            let store = FlussStore::new(
                rt.config.fluss_bootstrap.clone(),
                rt.config.fluss_database.clone(),
            );
            start_keeper(store, overlap, max_age, settings.save_every, token).await
        }
        StoreKind::File => {
            let store = FileStore::new(cursor_store::file_in(&settings.state_dir));
            start_keeper(store, overlap, max_age, settings.save_every, token).await
        }
        StoreKind::None => {
            start_keeper(
                MemoryStore::new(),
                overlap,
                max_age,
                settings.save_every,
                token,
            )
            .await
        }
    };
    let (resume, notes, keeper_task) = match started {
        Ok(k) => k,
        Err(e) => {
            tracing::error!(error = %e, "cannot start the cursor store");
            return ExitCode::from(2);
        }
    };

    let mut handler = handler::Handler::new(settings.parser.clone());
    source::run(
        &settings.source,
        resume,
        &mut handler,
        &writer,
        &rt.stats,
        &notes,
        rt.shutdown_token.clone(),
    )
    .await;

    // Stop reading, then flush what the writer still holds, then save the last cursor, then leave.
    tracing::info!("flushing the writer");
    drop(writer);
    if let Err(e) = writer_task.await {
        tracing::error!(error = %e, "the writer task failed");
        return ExitCode::FAILURE;
    }
    let _ = keeper_task.await;
    rt.finish().await;
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use cursor_store::Cursor;

    fn saved(value: i64) -> Option<Cursor> {
        Some(Cursor {
            value,
            updated_at: Timestamp::from_millis(0),
        })
    }

    const NOW: i64 = 1_800_000_000_000_000;
    const HOUR: i64 = 3_600_000_000;

    #[test]
    fn a_recent_cursor_resumes_before_the_overlap() {
        assert_eq!(
            resume_point(saved(NOW - HOUR), NOW, 5_000_000, 6 * HOUR),
            Some(NOW - HOUR - 5_000_000)
        );
    }

    #[test]
    fn an_old_cursor_or_none_means_start_from_now() {
        assert_eq!(
            resume_point(saved(NOW - 7 * HOUR), NOW, 5_000_000, 6 * HOUR),
            None
        );
        assert_eq!(resume_point(None, NOW, 5_000_000, 6 * HOUR), None);
    }

    #[test]
    fn a_cursor_from_the_future_is_ignored() {
        assert_eq!(
            resume_point(saved(NOW + HOUR), NOW, 5_000_000, 6 * HOUR),
            None
        );
    }

    #[test]
    fn the_limit_itself_still_resumes() {
        assert!(resume_point(saved(NOW - 6 * HOUR), NOW, 0, 6 * HOUR).is_some());
    }
}
