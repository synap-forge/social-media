//! Configuration from environment variables.
//!
//! Every problem is collected and reported together, so a deployment with three wrong variables shows all three at once.
//! Secrets are read with [`ConfigReader::secret`] and print as `<redacted>`.

use fluss_writer::Config as WriterConfig;
use std::collections::BTreeMap;
use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

/// A value that must never reach a log line.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

/// Everything that was wrong with the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    pub problems: Vec<String>,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "invalid configuration:")?;
        for p in &self.problems {
            writeln!(f, "  - {p}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ConfigError {}

/// Reads variables and remembers what went wrong. Call [`finish`](Self::finish) at the end.
pub struct ConfigReader {
    vars: BTreeMap<String, String>,
    problems: Vec<String>,
}

impl ConfigReader {
    pub fn from_process() -> Self {
        Self::from_pairs(std::env::vars())
    }

    pub fn from_pairs<K: Into<String>, V: Into<String>>(
        pairs: impl IntoIterator<Item = (K, V)>,
    ) -> Self {
        Self {
            vars: pairs
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
            problems: Vec::new(),
        }
    }

    fn raw(&self, name: &str) -> Option<&str> {
        self.vars
            .get(name)
            .map(|v| v.trim())
            .filter(|v| !v.is_empty())
    }

    /// A required text value. Returns an empty string (and records a problem) when missing.
    pub fn required(&mut self, name: &str) -> String {
        match self.raw(name) {
            Some(v) => v.to_string(),
            None => {
                self.problems.push(format!("{name} is required"));
                String::new()
            }
        }
    }

    pub fn optional(&self, name: &str) -> Option<String> {
        self.raw(name).map(str::to_string)
    }

    pub fn text_or(&self, name: &str, default: &str) -> String {
        self.raw(name).unwrap_or(default).to_string()
    }

    /// A required secret. The problem message never contains the value.
    pub fn secret(&mut self, name: &str) -> Secret {
        match self.raw(name) {
            Some(v) => Secret(v.to_string()),
            None => {
                self.problems.push(format!("{name} is required"));
                Secret(String::new())
            }
        }
    }

    /// A parsed value with a default. A value that does not parse is a problem; it is never replaced by the default.
    pub fn parse_or<T: FromStr>(&mut self, name: &str, default: T) -> T
    where
        T::Err: fmt::Display,
    {
        match self.raw(name) {
            None => default,
            Some(v) => match v.parse() {
                Ok(parsed) => parsed,
                Err(e) => {
                    self.problems
                        .push(format!("{name}={v:?} is not valid: {e}"));
                    default
                }
            },
        }
    }

    /// Like [`parse_or`](Self::parse_or) but the value must be at least `min`.
    pub fn parse_min<T: FromStr + PartialOrd + fmt::Display + Copy>(
        &mut self,
        name: &str,
        default: T,
        min: T,
    ) -> T
    where
        T::Err: fmt::Display,
    {
        let value = self.parse_or(name, default);
        if value < min {
            self.problems
                .push(format!("{name}={value} must be at least {min}"));
        }
        value
    }

    pub fn problem(&mut self, message: impl Into<String>) {
        self.problems.push(message.into());
    }

    /// `Ok(())` if nothing was wrong, otherwise every problem found.
    pub fn finish(self) -> Result<(), ConfigError> {
        if self.problems.is_empty() {
            Ok(())
        } else {
            Err(ConfigError {
                problems: self.problems,
            })
        }
    }
}

/// How log lines are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    Text,
    Json,
}

impl FromStr for LogFormat {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s.to_ascii_lowercase().as_str() {
            "text" => Ok(LogFormat::Text),
            "json" => Ok(LogFormat::Json),
            other => Err(format!("{other:?} is not text or json")),
        }
    }
}

/// The settings every collector binary has.
#[derive(Debug, Clone)]
pub struct CommonConfig {
    /// `FLUSS_BOOTSTRAP`: the Fluss coordinator address (required).
    pub fluss_bootstrap: String,
    /// `FLUSS_DATABASE`, default `social`.
    pub fluss_database: String,
    /// `DATA_DIR`, default `data`: the folder with `watchlist/`, `keywords/` and `thresholds/`.
    pub data_dir: PathBuf,
    /// `HEALTH_ADDR`, default `0.0.0.0:8080`. Use port 0 to let the system choose one.
    pub health_addr: SocketAddr,
    /// `HEALTH_MAX_SILENCE_SECONDS`, default 0 (off): report unhealthy when nothing succeeded for this long.
    pub health_max_silence: Option<Duration>,
    /// `LOG_FORMAT`, `text` (default) or `json`.
    pub log_format: LogFormat,
    /// `RUST_LOG`, default `info`.
    pub log_filter: String,
    /// `WRITER_BUFFER`, default 50,000 records.
    pub writer_buffer: usize,
    /// `WRITER_BATCH`, default 5,000 records.
    pub writer_batch: usize,
}

impl CommonConfig {
    pub fn read(r: &mut ConfigReader) -> Self {
        let max_silence = r.parse_or("HEALTH_MAX_SILENCE_SECONDS", 0u64);
        let default_addr: SocketAddr = ([0, 0, 0, 0], 8080).into();
        Self {
            fluss_bootstrap: r.required("FLUSS_BOOTSTRAP"),
            fluss_database: r.text_or("FLUSS_DATABASE", "social"),
            data_dir: PathBuf::from(r.text_or("DATA_DIR", "data")),
            health_addr: r.parse_or("HEALTH_ADDR", default_addr),
            health_max_silence: (max_silence > 0).then(|| Duration::from_secs(max_silence)),
            log_format: r.parse_or("LOG_FORMAT", LogFormat::Text),
            log_filter: r.text_or("RUST_LOG", "info"),
            writer_buffer: r.parse_min("WRITER_BUFFER", 50_000usize, 1),
            writer_batch: r.parse_min("WRITER_BATCH", 5_000usize, 1),
        }
    }

    /// The writer settings for these values.
    pub fn writer_config(&self) -> WriterConfig {
        WriterConfig {
            buffer_capacity: self.writer_buffer,
            batch_size: self.writer_batch,
            ..WriterConfig::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reader(pairs: &[(&str, &str)]) -> ConfigReader {
        ConfigReader::from_pairs(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())))
    }

    #[test]
    fn defaults_apply_when_only_the_required_variable_is_set() {
        let mut r = reader(&[("FLUSS_BOOTSTRAP", "fluss:9124")]);
        let c = CommonConfig::read(&mut r);
        r.finish().unwrap();
        assert_eq!(c.fluss_bootstrap, "fluss:9124");
        assert_eq!(c.fluss_database, "social");
        assert_eq!(c.health_addr.port(), 8080);
        assert_eq!(c.log_format, LogFormat::Text);
        assert_eq!(c.log_filter, "info");
        assert_eq!((c.writer_buffer, c.writer_batch), (50_000, 5_000));
        assert!(c.health_max_silence.is_none());
    }

    #[test]
    fn values_are_read_and_trimmed() {
        let mut r = reader(&[
            ("FLUSS_BOOTSTRAP", "  a:1 "),
            ("FLUSS_DATABASE", "wtest"),
            ("HEALTH_ADDR", "127.0.0.1:0"),
            ("HEALTH_MAX_SILENCE_SECONDS", "300"),
            ("LOG_FORMAT", "JSON"),
            ("WRITER_BUFFER", "100"),
        ]);
        let c = CommonConfig::read(&mut r);
        r.finish().unwrap();
        assert_eq!(c.fluss_bootstrap, "a:1");
        assert_eq!(c.fluss_database, "wtest");
        assert_eq!(c.health_max_silence, Some(Duration::from_secs(300)));
        assert_eq!(c.log_format, LogFormat::Json);
        assert_eq!(c.writer_config().buffer_capacity, 100);
    }

    #[test]
    fn every_problem_is_reported_at_once() {
        let mut r = reader(&[
            ("HEALTH_ADDR", "not-an-address"),
            ("LOG_FORMAT", "xml"),
            ("WRITER_BUFFER", "0"),
        ]);
        let _ = CommonConfig::read(&mut r);
        let e = r.finish().unwrap_err();
        assert_eq!(e.problems.len(), 4, "{e}");
        let text = e.to_string();
        assert!(text.contains("FLUSS_BOOTSTRAP is required"));
        assert!(text.contains("HEALTH_ADDR"));
        assert!(text.contains("LOG_FORMAT"));
        assert!(text.contains("WRITER_BUFFER=0 must be at least 1"));
    }

    #[test]
    fn a_bad_value_is_an_error_not_a_silent_default() {
        let mut r = reader(&[("N", "twelve")]);
        assert_eq!(r.parse_or("N", 5u32), 5);
        assert!(r.finish().is_err());
    }

    #[test]
    fn empty_values_count_as_missing() {
        let mut r = reader(&[("FLUSS_BOOTSTRAP", "   ")]);
        r.required("FLUSS_BOOTSTRAP");
        assert!(r.finish().is_err());
    }

    #[test]
    fn secrets_never_show_in_debug_display_or_errors() {
        let mut r = reader(&[("API_KEY", "hunter2-super-secret")]);
        let s = r.secret("API_KEY");
        assert_eq!(s.expose(), "hunter2-super-secret");
        assert!(!format!("{s:?}").contains("hunter2"));
        assert!(!format!("{s}").contains("hunter2"));
        let mut r2 = reader(&[]);
        let _ = r2.secret("API_KEY");
        let e = r2.finish().unwrap_err().to_string();
        assert!(e.contains("API_KEY is required"));
    }
}
