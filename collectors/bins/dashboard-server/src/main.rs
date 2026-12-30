//! The dashboard server, the only public service of the demo. It keeps a copy of the result tables in memory and serves
//! it as JSON, with the static page. Visitors never query Fluss, so its load
//! does not depend on their number. Search runs here, on the vectors held in memory (`search.rs`).
//!
//! Settings: `FLUSS_BOOTSTRAP` (required), `FLUSS_DATABASE` (`social`), `DATA_DIR` (`data`), `HTTP_ADDR`
//! (`0.0.0.0:8000`, public), `STATIC_DIR` (`web`), `HEALTH_ADDR` (`0.0.0.0:8080`, internal: `/healthz`, `/metrics`),
//! `MAX_REQUESTS` (256 at once),
//! `MODEL_DIR` (`model`, the search model: `query.int8.onnx` and `tokenizer.json`).

mod api;
mod fluss;
mod follow;
mod guard;
mod posts;
mod search;
mod view;

#[cfg(test)]
mod tests;

use collector_runtime::Runtime;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;
use watchlist::Data;

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("dashboard-server: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let (rt, (http_addr, static_dir, max_requests, model_dir)) =
        Runtime::start("dashboard-server", |r| {
            let default: SocketAddr = ([0, 0, 0, 0], 8000).into();
            (
                r.parse_or("HTTP_ADDR", default),
                PathBuf::from(r.text_or("STATIC_DIR", "web")),
                r.parse_or("MAX_REQUESTS", 256usize),
                PathBuf::from(r.text_or("MODEL_DIR", "model")),
            )
        })
        .await?;
    let data = Data::load(&rt.config.data_dir)?;
    let model = Arc::new(search::Model::load(&model_dir)?);

    let shared = follow::Shared::default();
    let feed = Arc::new(fluss::FlussFeed::new(
        rt.config.fluss_bootstrap.clone(),
        rt.config.fluss_database.clone(),
    ));
    for kind in view::TableKind::ALL {
        tokio::spawn(follow::follow(
            feed.clone(),
            kind,
            shared.clone(),
            rt.stats.clone(),
            rt.shutdown_token.clone(),
        ));
    }

    let limits = guard::Guard::new(max_requests, Duration::from_secs(10));
    let (metrics_limits, metrics_view) = (limits.clone(), shared.clone());
    rt.stats.attach_metrics(move || {
        let view = metrics_view.read().unwrap();
        let age = view
            .latest_post_window()
            .map_or(-1, |start| (follow::now_ms() - start) / 1000);
        format!(
            "{}# TYPE dashboard_data_stale gauge\ndashboard_data_stale {}\n# TYPE dashboard_latest_post_window_age_seconds gauge\ndashboard_latest_post_window_age_seconds {age}\n",
            metrics_limits.render(),
            u8::from(view.stale())
        )
    });

    let app = api::App {
        view: shared,
        places: Arc::new(data.places),
        model,
        searching: Arc::new(tokio::sync::Semaphore::new(api::SEARCHES_AT_ONCE)),
    };
    let listener = tokio::net::TcpListener::bind(http_addr).await?;
    tracing::info!(%http_addr, "serving the page");
    let token = rt.shutdown_token.clone();
    axum::serve(listener, api::router(app, limits, &static_dir))
        .with_graceful_shutdown(async move { token.cancelled().await })
        .await?;
    rt.finish().await;
    Ok(())
}
