//! The plumbing every collector binary needs, built once.
//!
//! ```no_run
//! # async fn demo() -> Result<(), Box<dyn std::error::Error>> {
//! use collector_runtime::Runtime;
//! let (rt, ()) = Runtime::start("my-collector", |_reader| ()).await?;
//! rt.stats.set_ready();
//! rt.shutdown_token.cancelled().await; // runs until SIGTERM or Ctrl-C
//! rt.finish().await;
//! # Ok(()) }
//! ```
//!
//! - [`config`]: settings from environment variables, every problem reported at once, secrets redacted;
//! - [`logging`]: `tracing`, level from `RUST_LOG`, text or JSON;
//! - [`shutdown`]: SIGTERM and Ctrl-C ask everything to stop;
//! - [`health`] and [`stats`]: `GET /healthz`, `/readyz` and `/metrics` for the container platform.

pub mod config;
pub mod health;
pub mod logging;
pub mod shutdown;
pub mod stats;

pub use config::{CommonConfig, ConfigError, ConfigReader, LogFormat, Secret};
pub use shutdown::{Shutdown, ShutdownToken};
pub use stats::{HealthStatus, Stats};

use std::net::SocketAddr;
use std::sync::Arc;
use tokio::task::JoinHandle;

/// A started collector process: configuration read, logging on, signal handlers installed, health endpoint listening.
pub struct Runtime {
    pub config: CommonConfig,
    pub stats: Arc<Stats>,
    pub shutdown: Shutdown,
    pub shutdown_token: ShutdownToken,
    /// The address the health endpoint listens on.
    pub health_addr: SocketAddr,
    health_task: JoinHandle<()>,
}

/// Why start-up failed.
#[derive(Debug)]
pub enum StartError {
    Config(ConfigError),
    Io(std::io::Error),
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StartError::Config(e) => write!(f, "{e}"),
            StartError::Io(e) => write!(f, "cannot start: {e}"),
        }
    }
}

impl std::error::Error for StartError {}

impl From<ConfigError> for StartError {
    fn from(e: ConfigError) -> Self {
        StartError::Config(e)
    }
}

impl Runtime {
    /// Reads the process environment. `extra` reads the settings of one binary from the same reader and returns them.
    pub async fn start<T>(
        service: &'static str,
        extra: impl FnOnce(&mut ConfigReader) -> T,
    ) -> Result<(Runtime, T), StartError> {
        Self::start_with(ConfigReader::from_process(), service, extra).await
    }

    /// Like [`start`](Self::start) with a given reader (tests use this).
    pub async fn start_with<T>(
        mut reader: ConfigReader,
        service: &'static str,
        extra: impl FnOnce(&mut ConfigReader) -> T,
    ) -> Result<(Runtime, T), StartError> {
        let config = CommonConfig::read(&mut reader);
        let extra = extra(&mut reader);
        reader.finish()?;

        logging::init(&config.log_filter, config.log_format, service);
        let (shutdown, shutdown_token) = Shutdown::new();
        shutdown.install_signal_handlers().map_err(StartError::Io)?;
        let stats = Stats::new(service, config.health_max_silence);
        let (health_addr, health_task) = health::serve(config.health_addr, stats.clone())
            .await
            .map_err(StartError::Io)?;
        tracing::info!(%health_addr, "health endpoint listening");
        Ok((
            Runtime {
                config,
                stats,
                shutdown,
                shutdown_token,
                health_addr,
                health_task,
            },
            extra,
        ))
    }

    /// Stops the health endpoint. Call it last, after the writer has been flushed.
    pub async fn finish(self) {
        self.health_task.abort();
        tracing::info!("stopped");
    }
}
