//! Around every request: a limit on how many run at once and for how long, security headers, and the numbers for
//! `/metrics`.

use axum::extract::{Request, State};
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;

/// Upper bounds of the duration buckets, in seconds.
const BUCKETS: [f64; 5] = [0.005, 0.025, 0.1, 0.5, 2.5];

pub struct Guard {
    permits: Semaphore,
    limit: Duration,
    /// Answers by class: 2xx, 3xx, 4xx, 5xx.
    answers: [AtomicU64; 4],
    buckets: [AtomicU64; BUCKETS.len()],
    micros: AtomicU64,
    rejected: AtomicU64,
}

impl Guard {
    pub fn new(concurrent: usize, limit: Duration) -> Arc<Guard> {
        Arc::new(Guard {
            permits: Semaphore::new(concurrent),
            limit,
            answers: Default::default(),
            buckets: Default::default(),
            micros: AtomicU64::new(0),
            rejected: AtomicU64::new(0),
        })
    }

    fn count(&self, status: StatusCode, took: Duration) {
        let class = usize::from(status.as_u16() / 100).clamp(2, 5) - 2;
        self.answers[class].fetch_add(1, Ordering::Relaxed);
        self.micros
            .fetch_add(took.as_micros() as u64, Ordering::Relaxed);
        for (bound, bucket) in BUCKETS.iter().zip(&self.buckets) {
            if took.as_secs_f64() <= *bound {
                bucket.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    pub fn render(&self) -> String {
        let load = |a: &AtomicU64| a.load(Ordering::Relaxed);
        let total: u64 = self.answers.iter().map(load).sum();
        let mut out = String::from("# TYPE dashboard_requests_total counter\n");
        for (class, count) in ["2xx", "3xx", "4xx", "5xx"].iter().zip(&self.answers) {
            out.push_str(&format!(
                "dashboard_requests_total{{class=\"{class}\"}} {}\n",
                load(count)
            ));
        }
        out.push_str("# TYPE dashboard_request_seconds histogram\n");
        for (bound, bucket) in BUCKETS.iter().zip(&self.buckets) {
            out.push_str(&format!(
                "dashboard_request_seconds_bucket{{le=\"{bound}\"}} {}\n",
                load(bucket)
            ));
        }
        out.push_str(&format!(
            "dashboard_request_seconds_bucket{{le=\"+Inf\"}} {total}\ndashboard_request_seconds_sum {:.6}\ndashboard_request_seconds_count {total}\n",
            load(&self.micros) as f64 / 1e6
        ));
        out.push_str(&format!(
            "# TYPE dashboard_requests_rejected_total counter\ndashboard_requests_rejected_total {}\n",
            load(&self.rejected)
        ));
        out
    }
}

fn refuse(status: StatusCode, message: &'static str) -> Response {
    (
        status,
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::CONTENT_TYPE, "application/json"),
            (header::RETRY_AFTER, "5"),
        ],
        format!("{{\"error\":\"{message}\"}}"),
    )
        .into_response()
}

pub async fn guard(State(guard): State<Arc<Guard>>, request: Request, next: Next) -> Response {
    let started = Instant::now();
    let api = request.uri().path().starts_with("/api/");
    let mut response = match guard.permits.try_acquire() {
        Ok(_permit) => tokio::time::timeout(guard.limit, next.run(request))
            .await
            .unwrap_or_else(|_| refuse(StatusCode::GATEWAY_TIMEOUT, "too slow")),
        Err(_) => {
            guard.rejected.fetch_add(1, Ordering::Relaxed);
            refuse(StatusCode::SERVICE_UNAVAILABLE, "busy")
        }
    };
    let headers = response.headers_mut();
    let mut set = |name: HeaderName, value: &'static str| {
        headers.insert(name, HeaderValue::from_static(value));
    };
    set(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    set(header::REFERRER_POLICY, "no-referrer");
    set(header::X_FRAME_OPTIONS, "DENY");
    // JSON only: nothing in it may load or run anything. Static files keep the policy of whoever serves them.
    if api {
        set(
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; frame-ancestors 'none'",
        );
    }
    guard.count(response.status(), started.elapsed());
    response
}
