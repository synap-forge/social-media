//! USGS earthquake poller: new and revised earthquakes near the tracked places, written to `quakes` and `quakes_latest`.
//!
//! It asks the public summary feed about once a minute with a conditional request (`If-Modified-Since`), so an unchanged
//! feed costs one small answer. An earthquake is revised after the first report; every new version is written (the log
//! keeps the history, the `_latest` table upserts by id). The time of the newest written version is kept in the cursor
//! store, so a restart does not write the same versions again. See `docs/spikes/usgs.md`.
//!
//! Data: USGS earthquake data is public domain; credit "U.S. Geological Survey".

mod poller;
mod usgs;

use collector_runtime::{ConfigReader, Runtime};
use cursor_store::{CursorKeeper, CursorNotes, CursorStore, FileStore, FlussStore, MemoryStore};
use event_model::Timestamp;
use extractor::Extractor;
use fluss_writer::{FlussSink, Writer};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;
use watchlist::Data;

const CURSOR_SOURCE: &str = "quakes";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StoreKind {
    Fluss,
    File,
    None,
}

struct Settings {
    poll: poller::Settings,
    store: StoreKind,
    state_dir: PathBuf,
    save_every: Duration,
    /// How far before the saved time a restart still writes versions again (milliseconds).
    overlap_ms: i64,
}

fn read_settings(r: &mut ConfigReader) -> Settings {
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
    Settings {
        poll: poller::Settings::read(r),
        store,
        state_dir: PathBuf::from(r.text_or("STATE_DIR", "state")),
        save_every: Duration::from_secs(r.parse_min("CURSOR_SAVE_SECONDS", 10u64, 1)),
        overlap_ms: r.parse_min("CURSOR_OVERLAP_SECONDS", 120i64, 0) * 1_000,
    }
}

/// Versions updated at or before this time were written by the run before the restart. `None` without a usable saved
/// time (none saved, or one from the future after a clock jump).
fn floor_from(saved: Option<cursor_store::Cursor>, now: Timestamp, overlap_ms: i64) -> Option<i64> {
    saved
        .filter(|c| c.value <= now.as_millis())
        .map(|c| c.value - overlap_ms)
}

async fn start_keeper<S: CursorStore + 'static>(
    store: S,
    overlap_ms: i64,
    save_every: Duration,
    token: collector_runtime::ShutdownToken,
) -> Result<(Option<i64>, CursorNotes, tokio::task::JoinHandle<()>), cursor_store::StoreError> {
    let (keeper, notes) = CursorKeeper::new(store, CURSOR_SOURCE)?;
    let saved = keeper.load().await;
    let floor = floor_from(saved, Timestamp::now(), overlap_ms);
    match (saved, floor) {
        (Some(c), Some(f)) => tracing::info!(
            saved_ms = c.value,
            floor_ms = f,
            "resuming from the saved position"
        ),
        (Some(c), None) => tracing::warn!(
            saved_ms = c.value,
            "the saved position is from the future; writing everything in the feed"
        ),
        (None, _) => tracing::info!("no saved position; writing everything in the feed"),
    }
    let task = tokio::spawn(keeper.run(save_every, token));
    Ok((floor, notes, task))
}

#[tokio::main]
async fn main() -> ExitCode {
    let (rt, settings) = match Runtime::start("quake-poller", read_settings).await {
        Ok(started) => started,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let data = match Data::load(&rt.config.data_dir) {
        Ok(data) => data,
        Err(e) => {
            tracing::error!(error = %e, "cannot load the data files");
            return ExitCode::from(2);
        }
    };
    let interval = settings
        .poll
        .interval_override
        .unwrap_or(Duration::from_secs(data.thresholds.quake_poll_seconds));
    tracing::info!(
        places = data.places.len(),
        interval_seconds = interval.as_secs(),
        min_magnitude = data.thresholds.min_quake_magnitude,
        max_distance_km = data.thresholds.quake_max_distance_km,
        calls_per_day = 86_400 / interval.as_secs().max(1),
        "polling plan"
    );

    let client = match reqwest::Client::builder()
        .user_agent(poller::USER_AGENT)
        .timeout(settings.poll.timeout)
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            tracing::error!(error = %e, "cannot build the HTTP client");
            return ExitCode::from(2);
        }
    };

    let (writer, writer_task) = Writer::spawn(
        FlussSink::new(
            rt.config.fluss_bootstrap.clone(),
            rt.config.fluss_database.clone(),
        ),
        rt.config.writer_config(),
    );
    rt.stats.attach_writer(writer.metrics_reader());

    let token = rt.shutdown_token.clone();
    let started = match settings.store {
        StoreKind::Fluss => {
            let store = FlussStore::new(
                rt.config.fluss_bootstrap.clone(),
                rt.config.fluss_database.clone(),
            );
            start_keeper(store, settings.overlap_ms, settings.save_every, token).await
        }
        StoreKind::File => {
            let store = FileStore::new(cursor_store::file_in(&settings.state_dir));
            start_keeper(store, settings.overlap_ms, settings.save_every, token).await
        }
        StoreKind::None => {
            start_keeper(
                MemoryStore::new(),
                settings.overlap_ms,
                settings.save_every,
                token,
            )
            .await
        }
    };
    let (floor, notes, keeper_task) = match started {
        Ok(k) => k,
        Err(e) => {
            tracing::error!(error = %e, "cannot start the cursor store");
            return ExitCode::from(2);
        }
    };

    let extractor = Extractor::new(&data);
    rt.stats.set_ready();
    poller::run(
        client,
        settings.poll,
        interval,
        &extractor,
        poller::State::new(floor),
        &writer,
        &rt.stats,
        Some(notes),
        rt.shutdown_token.clone(),
    )
    .await;

    // Stop polling, then flush what the writer still holds, then save the last position, then leave.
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

    #[test]
    fn the_floor_is_the_saved_time_minus_the_overlap() {
        let now = Timestamp::from_millis(1_000_000);
        assert_eq!(floor_from(saved(900_000), now, 120_000), Some(780_000));
        assert_eq!(floor_from(None, now, 120_000), None);
        assert_eq!(
            floor_from(saved(2_000_000), now, 120_000),
            None,
            "a saved time from the future is ignored"
        );
    }
}
