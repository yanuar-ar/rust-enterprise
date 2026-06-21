//! Structured logging (tracing, JSON) and Prometheus metrics setup.

use actix_web_prom::{PrometheusMetrics, PrometheusMetricsBuilder};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{fmt, EnvFilter};

/// Initialize the global tracing subscriber with JSON output.
///
/// Verbosity is controlled by `RUST_LOG` (defaults to `info`). Idempotent: a
/// second call is a no-op rather than a panic, which keeps tests safe.
pub fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer().json().with_current_span(true))
        .try_init();
}

/// Build the Prometheus middleware that auto-instruments HTTP request metrics
/// and serves them at `/metrics`.
pub fn metrics() -> PrometheusMetrics {
    PrometheusMetricsBuilder::new("api")
        .endpoint("/metrics")
        .build()
        .expect("failed to build Prometheus metrics middleware")
}
