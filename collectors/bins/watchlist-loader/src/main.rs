//! Writes the places of `data/watchlist/places.json` into the Fluss table `watchlist`, once, and exits.
//!
//! The Flink enricher joins events with this table, so it holds exactly the list the collectors used. Run it after every
//! change of `data/watchlist/`:
//!
//! ```text
//! FLUSS_BOOTSTRAP=host:9124 FLUSS_DATABASE=social DATA_DIR=data watchlist-loader [--prune] [--dry-run]
//! ```
//!
//! - A second run writes nothing: rows that are already identical are skipped.
//! - `--prune` also removes rows of places that are no longer in the file (it refuses an empty file).
//! - `--dry-run` only counts what would change.
//!
//! Exit codes: 0 done, 1 Fluss or the write failed, 2 bad settings or data.

mod fluss_target;
mod plan;

use collector_runtime::{CommonConfig, ConfigReader, logging};
use fluss_target::FlussTarget;
use plan::{Options, Row, sync};
use std::process::ExitCode;
use std::time::Duration;
use watchlist::Data;

fn parse_args(args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options::default();
    for arg in args {
        match arg.as_str() {
            "--prune" => options.prune = true,
            "--dry-run" => options.dry_run = true,
            other => {
                return Err(format!(
                    "unknown argument {other:?}; use --prune and --dry-run"
                ));
            }
        }
    }
    Ok(options)
}

#[tokio::main]
async fn main() -> ExitCode {
    let options = match parse_args(std::env::args().skip(1)) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let mut reader = ConfigReader::from_process();
    let config = CommonConfig::read(&mut reader);
    if let Err(e) = reader.finish() {
        eprintln!("{e}");
        return ExitCode::from(2);
    }
    logging::init(&config.log_filter, config.log_format, "watchlist-loader");

    let data = match Data::load(&config.data_dir) {
        Ok(d) => d,
        Err(e) => {
            tracing::error!(error = %e, "cannot load the data files");
            return ExitCode::from(2);
        }
    };
    let rows: Vec<Row> = data.places.iter().map(Row::from).collect();

    let mut target = match FlussTarget::connect(
        &config.fluss_bootstrap,
        &config.fluss_database,
        Duration::from_secs(30),
    )
    .await
    {
        Ok(t) => t,
        Err(e) => {
            tracing::error!(error = %e, "cannot reach the watchlist table");
            return ExitCode::from(1);
        }
    };
    match sync(&rows, &mut target, options).await {
        Ok(report) => {
            tracing::info!(
                places = rows.len(),
                created = report.created,
                updated = report.updated,
                unchanged = report.unchanged,
                removed = report.removed,
                dry_run = options.dry_run,
                "watchlist loaded"
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            tracing::error!(error = %e, "loading the watchlist failed");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_are_checked() {
        let none = parse_args(std::iter::empty()).unwrap();
        assert!(!none.prune && !none.dry_run);
        let both =
            parse_args(["--prune".to_string(), "--dry-run".to_string()].into_iter()).unwrap();
        assert!(both.prune && both.dry_run);
        assert!(parse_args(["--delete".to_string()].into_iter()).is_err());
    }
}
