use std::time::Instant;

use axum::{
    extract::{MatchedPath, Request, State},
    http::{HeaderMap, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::state::AppState;

/// Records HTTP request counts and duration histograms labeled by matched route and status code.
pub async fn http_metrics_middleware(req: Request, next: Next) -> Response {
    let method = req.method().to_string();
    let path = req
        .extensions()
        .get::<MatchedPath>()
        .map_or_else(|| "unmatched".to_string(), |p| p.as_str().to_string());

    let start = Instant::now();
    let response = next.run(req).await;

    if path != "/metrics" {
        let status = response.status().as_u16().to_string();
        let elapsed = start.elapsed().as_secs_f64();

        metrics::counter!(
            "http_requests_total",
            "method" => method.clone(),
            "path" => path.clone(),
            "status" => status.clone()
        )
        .increment(1);

        metrics::histogram!(
            "http_request_duration_seconds",
            "method" => method,
            "path" => path,
            "status" => status
        )
        .record(elapsed);
    }

    response
}

/// Exposes Prometheus metrics and live SQLx connection pool gauges at `GET /metrics`.
/// Protected by `METRICS_TOKEN` Bearer auth when configured.
pub async fn metrics_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(expected_token) = &state.config.metrics_token {
        let provided = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .unwrap_or("");

        if provided != expected_token {
            return (StatusCode::UNAUTHORIZED, "Unauthorized metrics scrape").into_response();
        }
    }

    let total = state.pool.size();
    let idle = u32::try_from(state.pool.num_idle()).unwrap_or(0);
    let active = total.saturating_sub(idle);

    metrics::gauge!("db_pool_connections", "state" => "active").set(f64::from(active));
    metrics::gauge!("db_pool_connections", "state" => "idle").set(f64::from(idle));

    match telemetry::prometheus_handle() {
        Some(handle) => (
            StatusCode::OK,
            [(
                header::CONTENT_TYPE,
                "text/plain; version=0.0.4; charset=utf-8",
            )],
            handle.render(),
        )
            .into_response(),
        None => (
            StatusCode::SERVICE_UNAVAILABLE,
            "Prometheus recorder unavailable",
        )
            .into_response(),
    }
}
