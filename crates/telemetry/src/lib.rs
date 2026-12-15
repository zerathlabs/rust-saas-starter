use std::{fmt, future::Future, sync::OnceLock};

use common::Config;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use tracing::{Instrument, field};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

static PROMETHEUS_HANDLE: OnceLock<Option<PrometheusHandle>> = OnceLock::new();

/// Initializes structured tracing (`json` in production, `pretty` in dev/test).
pub fn init_tracing(config: &Config) {
    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "server=debug,worker=debug,tower_http=info,sqlx=warn".into());

    let registry = tracing_subscriber::registry().with(env_filter);

    if config.environment == "production" {
        registry
            .with(tracing_subscriber::fmt::layer().json())
            .init();
    } else {
        registry
            .with(tracing_subscriber::fmt::layer().pretty())
            .init();
    }
}

/// Returns the process-wide Prometheus recorder handle, installing it once on first use.
pub fn prometheus_handle() -> Option<&'static PrometheusHandle> {
    PROMETHEUS_HANDLE
        .get_or_init(|| match PrometheusBuilder::new().install_recorder() {
            Ok(handle) => Some(handle),
            Err(err) => {
                tracing::warn!(error = %err, "Failed to install Prometheus metrics recorder");
                None
            }
        })
        .as_ref()
}

/// Wraps a database operation in an OpenTelemetry-aligned `tracing` span.
pub async fn with_db_span<T, E, F>(table: &str, operation: &str, fut: F) -> Result<T, E>
where
    E: fmt::Display,
    F: Future<Output = Result<T, E>>,
{
    let span = tracing::info_span!(
        "db_operation",
        "db.system" = "postgresql",
        "db.collection.name" = table,
        "db.operation.name" = operation,
        "otel.status_code" = field::Empty,
    );
    let record_span = span.clone();

    async move {
        let result = fut.await;
        match &result {
            Ok(_) => {
                let _ = record_span.record("otel.status_code", "OK");
            }
            Err(err) => {
                let _ = record_span.record("otel.status_code", "ERROR");
                tracing::warn!(
                    table,
                    operation,
                    error = %err,
                    "Database operation returned error"
                );
            }
        }
        result
    }
    .instrument(span)
    .await
}
