//! Fixed-cardinality process metrics for authenticated local scraping.
use axum::http::{Method, StatusCode};
use std::{
    fmt::Write as _,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

const METHODS: [&str; 8] = [
    "GET", "POST", "PUT", "PATCH", "DELETE", "OPTIONS", "HEAD", "OTHER",
];
const STATUS_CLASSES: [&str; 6] = ["1xx", "2xx", "3xx", "4xx", "5xx", "other"];
const COUNTERS: usize = METHODS.len() * STATUS_CLASSES.len();
const DURATION_BUCKETS_NS: [u64; 11] = [
    5_000_000,
    10_000_000,
    25_000_000,
    50_000_000,
    100_000_000,
    250_000_000,
    500_000_000,
    1_000_000_000,
    2_500_000_000,
    5_000_000_000,
    10_000_000_000,
];
const DURATION_BUCKET_LABELS: [&str; 11] = [
    "0.005", "0.01", "0.025", "0.05", "0.1", "0.25", "0.5", "1", "2.5", "5", "10",
];
const DURATION_BUCKET_COUNT: usize = DURATION_BUCKETS_NS.len() + 1;

pub(super) struct ApiMetrics {
    started_at: Instant,
    requests: [AtomicU64; COUNTERS],
    response_duration_buckets: [AtomicU64; DURATION_BUCKET_COUNT],
    response_duration_count: AtomicU64,
    response_duration_sum_ns: AtomicU64,
}

impl Default for ApiMetrics {
    fn default() -> Self {
        Self {
            started_at: Instant::now(),
            requests: std::array::from_fn(|_| AtomicU64::new(0)),
            response_duration_buckets: std::array::from_fn(|_| AtomicU64::new(0)),
            response_duration_count: AtomicU64::new(0),
            response_duration_sum_ns: AtomicU64::new(0),
        }
    }
}

impl ApiMetrics {
    pub(super) fn observe(
        &self,
        method: &Method,
        status: StatusCode,
        duration: Duration,
        is_metrics: bool,
    ) {
        // Scrapes must not change the value they return.
        if is_metrics {
            return;
        }
        let method_index = METHODS
            .iter()
            .position(|candidate| *candidate == method.as_str())
            .unwrap_or(METHODS.len() - 1);
        let status_index = match status.as_u16() / 100 {
            1 => 0,
            2 => 1,
            3 => 2,
            4 => 3,
            5 => 4,
            _ => STATUS_CLASSES.len() - 1,
        };
        self.requests[method_index * STATUS_CLASSES.len() + status_index]
            .fetch_add(1, Ordering::Relaxed);

        let duration_ns = duration.as_nanos().min(u64::MAX as u128) as u64;
        let bucket_index = DURATION_BUCKETS_NS
            .iter()
            .position(|bound| duration_ns <= *bound)
            .unwrap_or(DURATION_BUCKETS_NS.len());
        self.response_duration_buckets[bucket_index].fetch_add(1, Ordering::Relaxed);
        self.response_duration_count.fetch_add(1, Ordering::Relaxed);
        self.response_duration_sum_ns
            .fetch_add(duration_ns, Ordering::Relaxed);
    }

    pub(super) fn render(&self) -> String {
        let mut output = String::from(
            "# HELP botbook_http_requests_total HTTP responses by bounded method and status class.\n\
             # TYPE botbook_http_requests_total counter\n",
        );
        for (method_index, method) in METHODS.iter().enumerate() {
            for (status_index, status_class) in STATUS_CLASSES.iter().enumerate() {
                let value = self.requests[method_index * STATUS_CLASSES.len() + status_index]
                    .load(Ordering::Relaxed);
                let _ = writeln!(
                    output,
                    "botbook_http_requests_total{{method=\"{method}\",status_class=\"{status_class}\"}} {value}"
                );
            }
        }
        let _ = writeln!(
            output,
            "# HELP botbook_http_response_duration_seconds Time from request middleware entry until the middleware returns a response."
        );
        let _ = writeln!(
            output,
            "# TYPE botbook_http_response_duration_seconds histogram"
        );
        let mut cumulative = 0_u64;
        for (index, label) in DURATION_BUCKET_LABELS.iter().enumerate() {
            cumulative = cumulative
                .saturating_add(self.response_duration_buckets[index].load(Ordering::Relaxed));
            let _ = writeln!(
                output,
                "botbook_http_response_duration_seconds_bucket{{le=\"{label}\"}} {cumulative}"
            );
        }
        cumulative = cumulative.saturating_add(
            self.response_duration_buckets[DURATION_BUCKETS_NS.len()].load(Ordering::Relaxed),
        );
        let _ = writeln!(
            output,
            "botbook_http_response_duration_seconds_bucket{{le=\"+Inf\"}} {cumulative}"
        );
        let duration_sum_ns = self.response_duration_sum_ns.load(Ordering::Relaxed);
        let _ = writeln!(
            output,
            "botbook_http_response_duration_seconds_sum {}.{:09}",
            duration_sum_ns / 1_000_000_000,
            duration_sum_ns % 1_000_000_000
        );
        let _ = writeln!(
            output,
            "botbook_http_response_duration_seconds_count {}",
            self.response_duration_count.load(Ordering::Relaxed)
        );
        let _ = writeln!(
            output,
            "# HELP botbook_process_uptime_seconds Process uptime in seconds."
        );
        let _ = writeln!(output, "# TYPE botbook_process_uptime_seconds gauge");
        let _ = writeln!(
            output,
            "botbook_process_uptime_seconds {}",
            self.started_at.elapsed().as_secs()
        );
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_method_and_status_map_to_fixed_labels() {
        let metrics = ApiMetrics::default();
        let method = Method::from_bytes(b"X-UNBOUNDED-METHOD").unwrap();
        metrics.observe(
            &method,
            StatusCode::IM_A_TEAPOT,
            Duration::from_millis(1),
            false,
        );
        let rendered = metrics.render();
        assert!(rendered.contains("method=\"OTHER\",status_class=\"4xx\"} 1"));
        assert!(!rendered.contains("X-UNBOUNDED-METHOD"));
        assert!(!rendered.contains("IM_A_TEAPOT"));
        assert_eq!(
            rendered.matches("botbook_http_requests_total{").count(),
            COUNTERS
        );
    }

    #[test]
    fn scrapes_do_not_increment_their_own_counter() {
        let metrics = ApiMetrics::default();
        metrics.observe(&Method::GET, StatusCode::OK, Duration::from_secs(1), true);
        assert!(
            metrics
                .render()
                .contains("method=\"GET\",status_class=\"2xx\"} 0")
        );
        assert!(metrics.render().contains("duration_seconds_count 0"));
    }

    #[test]
    fn histogram_buckets_are_cumulative_and_include_exact_boundaries() {
        let metrics = ApiMetrics::default();
        metrics.observe(
            &Method::GET,
            StatusCode::OK,
            Duration::from_nanos(5_000_000),
            false,
        );
        metrics.observe(
            &Method::POST,
            StatusCode::NOT_FOUND,
            Duration::from_nanos(5_000_001),
            false,
        );
        metrics.observe(
            &Method::POST,
            StatusCode::NOT_FOUND,
            Duration::from_nanos(10_000_000_001),
            false,
        );
        let rendered = metrics.render();
        assert!(rendered.contains("duration_seconds_bucket{le=\"0.005\"} 1"));
        assert!(rendered.contains("duration_seconds_bucket{le=\"0.01\"} 2"));
        assert!(rendered.contains("duration_seconds_bucket{le=\"10\"} 2"));
        assert!(rendered.contains("duration_seconds_bucket{le=\"+Inf\"} 3"));
        assert!(rendered.contains("duration_seconds_sum 10.010000002"));
        assert!(rendered.contains("duration_seconds_count 3"));
    }

    #[test]
    fn concurrent_observations_increment_counters_and_histogram() {
        let metrics = ApiMetrics::default();
        std::thread::scope(|scope| {
            for _ in 0..8 {
                let metrics = &metrics;
                scope.spawn(move || {
                    for _ in 0..1_000 {
                        metrics.observe(
                            &Method::GET,
                            StatusCode::OK,
                            Duration::from_millis(1),
                            false,
                        );
                    }
                });
            }
        });
        let rendered = metrics.render();
        assert!(rendered.contains("method=\"GET\",status_class=\"2xx\"} 8000"));
        assert!(rendered.contains("duration_seconds_bucket{le=\"0.005\"} 8000"));
        assert!(rendered.contains("duration_seconds_bucket{le=\"+Inf\"} 8000"));
        assert!(rendered.contains("duration_seconds_sum 8.000000000"));
        assert!(rendered.contains("duration_seconds_count 8000"));
    }
}
