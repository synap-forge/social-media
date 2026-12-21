//! Environment Canada alerts reader: CAP weather alerts for the tracked places, written to `alerts` and `alerts_latest`.
//!
//! New messages arrive over the public AMQP broker as notifications that name a CAP file; the file is fetched over
//! HTTPS. After a start or a reconnect the HTTP directory listing fills any gap. See `docs/spikes/ec-alerts.md`.
//!
//! Data: Contains information licenced under the Data Server End-use Licence of Environment and Climate Change Canada.

mod cap;
mod pipeline;
mod source;
mod tracker;

use collector_runtime::{ConfigReader, Runtime};
use cursor_store::{
    Cursor, CursorKeeper, CursorNotes, CursorStore, FileStore, FlussStore, MemoryStore,
};
use event_model::Timestamp;
use fluss_writer::{FlussSink, Writer};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;
use tokio::sync::mpsc;
use watchlist::Data;

const CURSOR_SOURCE: &str = "alerts";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StoreKind {
    Fluss,
    File,
    None,
}

struct Settings {
    amqp: source::Amqp,
    pipeline: pipeline::Settings,
    timeout: Duration,
    catch_up_hours: u64,
    catch_up_minutes: u64,
    /// Where the publication time of the newest handled file is kept between runs.
    store: StoreKind,
    state_dir: PathBuf,
    save_every: Duration,
    /// How far before the saved time a restart starts reading again (so a file that was late is not missed).
    overlap: Duration,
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
        amqp: source::Amqp {
            uri: r.text_or(
                "AMQP_URI",
                "amqps://anonymous:anonymous@dd.weather.gc.ca:5671/%2f",
            ),
            exchange: r.text_or("AMQP_EXCHANGE", "xpublic"),
            topic: r.text_or("AMQP_TOPIC", "v02.post.*.WXO-DD.alerts.cap.#"),
            queue: r.text_or("AMQP_QUEUE", "q_anonymous.social-media-demo.alerts-reader"),
        },
        pipeline: pipeline::Settings {
            fallback_base: r.text_or("CAP_FALLBACK_BASE", "https://dd.weather.gc.ca/"),
            listing_base: r.text_or(
                "CAP_LISTING_BASE",
                "https://dd.weather.gc.ca/today/alerts/cap/",
            ),
            retries: r.parse_or("RETRIES", 3u32),
            backoff: Duration::from_secs(2),
            on_first_catch_up: std::sync::Arc::new(|| {}),
        },
        catch_up_hours: r.parse_min("CATCHUP_HOURS", 6u64, 1),
        catch_up_minutes: r.parse_min("CATCHUP_INTERVAL_MINUTES", 15u64, 1),
        timeout: Duration::from_secs(r.parse_min("HTTP_TIMEOUT_SECONDS", 30u64, 1)),
        store,
        state_dir: PathBuf::from(r.text_or("STATE_DIR", "state")),
        save_every: Duration::from_secs(r.parse_min("CURSOR_SAVE_SECONDS", 10u64, 1)),
        overlap: Duration::from_secs(r.parse_min("CURSOR_OVERLAP_MINUTES", 30u64, 0) * 60),
    }
}

/// Where the first catch-up starts: the saved publication time minus the overlap, but never earlier than the lookback
/// window and never from the future (a clock jump). Without a usable saved time it is the start of the lookback window.
fn catch_up_start(
    saved: Option<Cursor>,
    now: Timestamp,
    lookback: Duration,
    overlap: Duration,
) -> Timestamp {
    let earliest = now.as_millis() - lookback.as_millis() as i64;
    let from_saved = saved
        .filter(|c| c.value <= now.as_millis())
        .map(|c| c.value - overlap.as_millis() as i64);
    Timestamp::from_millis(from_saved.map_or(earliest, |at| at.max(earliest)))
}

/// Loads the saved time and keeps saving the newest one until shutdown. Returns where the first catch-up starts.
async fn start_keeper<S: CursorStore + 'static>(
    store: S,
    lookback: Duration,
    overlap: Duration,
    save_every: Duration,
    token: collector_runtime::ShutdownToken,
) -> Result<(Timestamp, CursorNotes, tokio::task::JoinHandle<()>), cursor_store::StoreError> {
    let (keeper, notes) = CursorKeeper::new(store, CURSOR_SOURCE)?;
    let saved = keeper.load().await;
    let now = Timestamp::now();
    let start = catch_up_start(saved, now, lookback, overlap);
    match saved {
        Some(c) if c.value >= now.as_millis() - lookback.as_millis() as i64 => {
            tracing::info!(
                saved_ms = c.value,
                catch_up_from_ms = start.as_millis(),
                overlap_minutes = overlap.as_secs() / 60,
                "resuming from the saved position"
            )
        }
        Some(c) => tracing::warn!(
            saved_ms = c.value,
            catch_up_from_ms = start.as_millis(),
            "the saved position is older than the catch-up window; reading only the window (the gap is not filled)"
        ),
        None => tracing::info!(
            catch_up_from_ms = start.as_millis(),
            "no saved position; reading the whole catch-up window"
        ),
    }
    let task = tokio::spawn(keeper.run(save_every, token));
    Ok((start, notes, task))
}

#[tokio::main]
async fn main() -> ExitCode {
    let (rt, settings) = match Runtime::start("alerts-reader", read_settings).await {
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
    let places: Vec<_> = data.places.iter().cloned().collect();
    tracing::info!(places = places.len(), "watching places for alerts");

    let client = match reqwest::Client::builder()
        .user_agent(source::USER_AGENT)
        .timeout(settings.timeout)
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            tracing::error!(error = %e, "cannot build the HTTP client");
            return ExitCode::from(2);
        }
    };

    let sink = FlussSink::new(
        rt.config.fluss_bootstrap.clone(),
        rt.config.fluss_database.clone(),
    );
    let (writer, writer_task) = Writer::spawn(sink, rt.config.writer_config());
    rt.stats.attach_writer(writer.metrics_reader());

    let lookback = Duration::from_secs(settings.catch_up_hours * 3600);
    let token = rt.shutdown_token.clone();
    let started = match settings.store {
        StoreKind::Fluss => {
            let store = FlussStore::new(
                rt.config.fluss_bootstrap.clone(),
                rt.config.fluss_database.clone(),
            );
            start_keeper(
                store,
                lookback,
                settings.overlap,
                settings.save_every,
                token,
            )
            .await
        }
        StoreKind::File => {
            let store = FileStore::new(cursor_store::file_in(&settings.state_dir));
            start_keeper(
                store,
                lookback,
                settings.overlap,
                settings.save_every,
                token,
            )
            .await
        }
        StoreKind::None => {
            start_keeper(
                MemoryStore::new(),
                lookback,
                settings.overlap,
                settings.save_every,
                token,
            )
            .await
        }
    };
    let (first_since, notes, keeper_task) = match started {
        Ok(k) => k,
        Err(e) => {
            tracing::error!(error = %e, "cannot start the cursor store");
            return ExitCode::from(2);
        }
    };

    let (jobs, queue) = mpsc::channel(1_000);
    let listener = {
        let (token, stats) = (rt.shutdown_token.clone(), rt.stats.clone());
        tokio::spawn(source::listen(
            settings.amqp,
            jobs.clone(),
            token,
            move || stats.set_ready(),
        ))
    };
    let ticker = tokio::spawn(source::catch_up_ticker(
        jobs,
        rt.shutdown_token.clone(),
        first_since,
        Duration::from_secs(settings.catch_up_minutes * 60),
    ));

    let mut pipeline_settings = settings.pipeline;
    pipeline_settings.on_first_catch_up = {
        let stats = rt.stats.clone();
        std::sync::Arc::new(move || stats.set_ready())
    };
    pipeline::Pipeline::new(client, pipeline_settings, places)
        .with_notes(notes)
        .run(queue, &writer, &rt.stats, rt.shutdown_token.clone())
        .await;

    // Stop reading, then flush what the writer still holds, then leave.
    tracing::info!("flushing the writer");
    let _ = listener.await;
    let _ = ticker.await;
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

    const NOW: i64 = 1_800_000_000_000;
    const HOUR: i64 = 3_600_000;

    fn saved(value: i64) -> Option<Cursor> {
        Some(Cursor {
            value,
            updated_at: Timestamp::from_millis(0),
        })
    }

    fn start(saved: Option<Cursor>) -> i64 {
        catch_up_start(
            saved,
            Timestamp::from_millis(NOW),
            Duration::from_secs(6 * 3600),
            Duration::from_secs(30 * 60),
        )
        .as_millis()
    }

    #[test]
    fn a_recent_saved_time_starts_the_catch_up_before_the_overlap() {
        assert_eq!(start(saved(NOW - HOUR)), NOW - HOUR - 30 * 60_000);
    }

    #[test]
    fn no_saved_time_reads_the_whole_window() {
        assert_eq!(start(None), NOW - 6 * HOUR);
    }

    #[test]
    fn an_old_saved_time_is_cut_to_the_window() {
        assert_eq!(start(saved(NOW - 20 * HOUR)), NOW - 6 * HOUR);
        // Just inside the window, the overlap would reach beyond it and is cut too.
        assert_eq!(start(saved(NOW - 6 * HOUR + 60_000)), NOW - 6 * HOUR);
    }

    #[test]
    fn a_saved_time_from_the_future_is_ignored() {
        assert_eq!(start(saved(NOW + HOUR)), NOW - 6 * HOUR);
    }
}
