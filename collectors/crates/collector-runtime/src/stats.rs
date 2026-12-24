//! Counters and the health decision.

use fluss_writer::MetricsReader;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// What a collector reports about itself. Share it as `Arc<Stats>`.
pub struct Stats {
    service: &'static str,
    started: Instant,
    ready: AtomicBool,
    events_read: AtomicU64,
    /// Unix milliseconds of the last success, 0 if none yet.
    last_success_ms: AtomicU64,
    max_silence: Option<Duration>,
    writer: Mutex<Option<MetricsReader>>,
    extra: Mutex<Option<Box<dyn Fn() -> String + Send>>>,
}

/// The answer of the health endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthStatus {
    pub healthy: bool,
    pub detail: String,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Stats {
    pub fn new(service: &'static str, max_silence: Option<Duration>) -> Arc<Stats> {
        Arc::new(Stats {
            service,
            started: Instant::now(),
            ready: AtomicBool::new(false),
            events_read: AtomicU64::new(0),
            last_success_ms: AtomicU64::new(0),
            max_silence,
            writer: Mutex::new(None),
            extra: Mutex::new(None),
        })
    }

    /// The binary calls this once it has loaded its data and started its main loop.
    pub fn set_ready(&self) {
        self.last_success_ms.store(now_ms(), Ordering::Relaxed);
        self.ready.store(true, Ordering::Relaxed);
    }

    /// `n` more source events were read (before filtering).
    pub fn read(&self, n: u64) {
        self.events_read.fetch_add(n, Ordering::Relaxed);
    }

    /// Something worked: a poll answered, a message was handled. Resets the silence clock.
    pub fn success(&self) {
        self.last_success_ms.store(now_ms(), Ordering::Relaxed);
    }

    /// Reports the writer's counters too.
    pub fn attach_writer(&self, reader: MetricsReader) {
        *self.writer.lock().unwrap() = Some(reader);
    }

    /// Adds a service's own metrics, in Prometheus text format, to `/metrics`.
    pub fn attach_metrics(&self, render: impl Fn() -> String + Send + 'static) {
        *self.extra.lock().unwrap() = Some(Box::new(render));
    }

    pub fn health(&self) -> HealthStatus {
        if !self.ready.load(Ordering::Relaxed) {
            return HealthStatus {
                healthy: false,
                detail: "starting".into(),
            };
        }
        if let Some(limit) = self.max_silence {
            let silent_ms = now_ms().saturating_sub(self.last_success_ms.load(Ordering::Relaxed));
            if silent_ms > limit.as_millis() as u64 {
                return HealthStatus {
                    healthy: false,
                    detail: format!(
                        "no success for {} s (limit {} s)",
                        silent_ms / 1000,
                        limit.as_secs()
                    ),
                };
            }
        }
        HealthStatus {
            healthy: true,
            detail: "ok".into(),
        }
    }

    /// Prometheus text format.
    pub fn render_metrics(&self) -> String {
        let service = self.service;
        let mut out = String::new();
        let mut line = |name: &str, help: &str, kind: &str, value: String| {
            out.push_str(&format!("# HELP {name} {help}\n# TYPE {name} {kind}\n{name}{{service=\"{service}\"}} {value}\n"));
        };
        line(
            "collector_uptime_seconds",
            "Seconds since the process started",
            "gauge",
            self.started.elapsed().as_secs().to_string(),
        );
        line(
            "collector_events_read_total",
            "Source events read, before filtering",
            "counter",
            self.events_read.load(Ordering::Relaxed).to_string(),
        );
        let last = self.last_success_ms.load(Ordering::Relaxed);
        line(
            "collector_last_success_timestamp_seconds",
            "Unix time of the last success, 0 if none",
            "gauge",
            format!("{:.3}", last as f64 / 1000.0),
        );
        if let Some(w) = self.writer.lock().unwrap().as_ref() {
            let m = w.snapshot();
            line(
                "collector_events_written_total",
                "Events written to Fluss",
                "counter",
                m.written.to_string(),
            );
            line(
                "collector_events_dropped_total",
                "Events dropped because the buffer was full",
                "counter",
                m.dropped.to_string(),
            );
            line(
                "collector_flushes_total",
                "Successful batch writes",
                "counter",
                m.flushes.to_string(),
            );
            line(
                "collector_failed_flushes_total",
                "Failed batch writes (retried)",
                "counter",
                m.failed_flushes.to_string(),
            );
            line(
                "collector_last_flush_seconds",
                "Duration of the last successful write",
                "gauge",
                format!("{:.6}", m.last_flush_micros as f64 / 1e6),
            );
            line(
                "collector_buffer_buffered",
                "Events waiting in the buffer",
                "gauge",
                m.buffered.to_string(),
            );
            line(
                "collector_buffer_capacity",
                "Size of the buffer",
                "gauge",
                m.buffer_capacity.to_string(),
            );
        }
        if let Some(extra) = self.extra.lock().unwrap().as_ref() {
            out.push_str(&extra());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn not_healthy_until_ready() {
        let s = Stats::new("test", None);
        assert_eq!(
            s.health(),
            HealthStatus {
                healthy: false,
                detail: "starting".into()
            }
        );
        s.set_ready();
        assert!(s.health().healthy);
    }

    #[test]
    fn without_a_silence_limit_a_quiet_source_stays_healthy() {
        let s = Stats::new("test", None);
        s.set_ready();
        s.last_success_ms.store(1, Ordering::Relaxed); // long ago
        assert!(s.health().healthy);
    }

    #[test]
    fn with_a_silence_limit_old_success_is_unhealthy_and_a_new_one_recovers() {
        let s = Stats::new("test", Some(Duration::from_secs(60)));
        s.set_ready();
        assert!(s.health().healthy);
        s.last_success_ms
            .store(now_ms() - 120_000, Ordering::Relaxed);
        let h = s.health();
        assert!(!h.healthy);
        assert!(h.detail.contains("no success for 12"), "{}", h.detail);
        s.success();
        assert!(s.health().healthy);
    }

    #[test]
    fn metrics_have_the_service_label_and_counters() {
        let s = Stats::new("weather-poller", None);
        s.set_ready();
        s.read(3);
        s.read(4);
        let m = s.render_metrics();
        assert!(
            m.contains("collector_events_read_total{service=\"weather-poller\"} 7"),
            "{m}"
        );
        assert!(m.contains("# TYPE collector_uptime_seconds gauge"));
        assert!(
            !m.contains("collector_events_written_total"),
            "no writer attached yet"
        );
    }
}
