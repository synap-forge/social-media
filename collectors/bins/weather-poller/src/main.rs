//! Open-Meteo poller: model weather for the tracked places, every few minutes, written to `observations`.
//!
//! The values are Open-Meteo's 15-minute model conditions, not station readings. See `docs/spikes/open-meteo.md`
//! for the terms of the free API (non-commercial use, attribution, call limits).

mod open_meteo;
mod poller;

use collector_runtime::Runtime;
use fluss_writer::{FlussSink, Writer};
use std::process::ExitCode;
use std::time::Duration;
use watchlist::{Data, Place};

#[tokio::main]
async fn main() -> ExitCode {
    let (rt, settings) = match Runtime::start("weather-poller", poller::Settings::read).await {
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
    let places: Vec<&Place> = data.places.iter().collect();
    let interval = settings
        .interval_override
        .unwrap_or(Duration::from_secs(data.thresholds.weather_poll_seconds));
    let calls = match poller::check_budget(places.len(), interval, settings.max_calls_per_day) {
        Ok(calls) => calls,
        Err(e) => {
            tracing::error!("{e}");
            return ExitCode::from(2);
        }
    };
    tracing::info!(
        places = places.len(),
        interval_seconds = interval.as_secs(),
        calls_per_day = calls,
        limit = settings.max_calls_per_day,
        "polling plan"
    );

    let client = match reqwest::Client::builder()
        .user_agent(poller::USER_AGENT)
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
    rt.stats.set_ready();

    poller::run(
        client,
        settings,
        interval,
        places,
        &writer,
        &rt.stats,
        rt.shutdown_token.clone(),
    )
    .await;

    // Stop reading, then flush what the writer still holds, then leave.
    tracing::info!("flushing the writer");
    drop(writer);
    if let Err(e) = writer_task.await {
        tracing::error!(error = %e, "the writer task failed");
        return ExitCode::FAILURE;
    }
    rt.finish().await;
    ExitCode::SUCCESS
}
