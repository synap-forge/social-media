//! Structured logging with `tracing`. The level comes from `RUST_LOG`, the format from `LOG_FORMAT`.
//!
//! **Privacy rule:** log counts, codes, ids of places and error kinds, never post text, handles, DIDs, links or IP
//! addresses. The test `tests/log_privacy.rs` scans every logging call in the workspace for such names.

use crate::config::LogFormat;
use std::io::IsTerminal;
use tracing_subscriber::EnvFilter;

/// Starts logging to stderr. Calling it twice is harmless (the second call does nothing).
pub fn init(filter: &str, format: LogFormat, service: &'static str) {
    let filter = EnvFilter::try_new(filter).unwrap_or_else(|_| EnvFilter::new("info"));
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(std::io::stderr().is_terminal())
        .with_writer(std::io::stderr);
    let result = match format {
        LogFormat::Text => builder.try_init(),
        LogFormat::Json => builder.json().try_init(),
    };
    if result.is_ok() {
        tracing::info!(
            service,
            version = env!("CARGO_PKG_VERSION"),
            "logging started"
        );
    }
}
