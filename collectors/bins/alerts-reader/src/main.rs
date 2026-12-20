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
use fluss_writer::{FlussSink, Writer};
use std::process::ExitCode;
use std::time::Duration;
use tokio::sync::mpsc;
use watchlist::Data;

struct Settings {
    amqp: source::Amqp,
    pipeline: pipeline::Settings,
    timeout: Duration,
    catch_up_hours: u64,
    catch_up_minutes: u64,
}

fn read_settings(r: &mut ConfigReader) -> Settings {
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
    }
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
        Duration::from_secs(settings.catch_up_hours * 3600),
        Duration::from_secs(settings.catch_up_minutes * 60),
    ));

    let mut pipeline_settings = settings.pipeline;
    pipeline_settings.on_first_catch_up = {
        let stats = rt.stats.clone();
        std::sync::Arc::new(move || stats.set_ready())
    };
    pipeline::Pipeline::new(client, pipeline_settings, places)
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
    rt.finish().await;
    ExitCode::SUCCESS
}
