use std::net::SocketAddr;

use axum::{Json, Router, extract::State, http::StatusCode, response::IntoResponse, routing::get};
use db::PgPool;
use serde::Serialize;
use tokio_util::sync::CancellationToken;

#[derive(Serialize)]
struct WorkerHealthResponse {
    status: &'static str,
    database: &'static str,
    version: &'static str,
}

async fn live_handler() -> impl IntoResponse {
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "status": "alive",
            "version": env!("CARGO_PKG_VERSION"),
        })),
    )
}

async fn healthz_handler(State(pool): State<PgPool>) -> impl IntoResponse {
    let db_ok = db::health_check(&pool).await;
    let status_code = if db_ok {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };

    (
        status_code,
        Json(WorkerHealthResponse {
            status: if db_ok { "ok" } else { "degraded" },
            database: if db_ok { "connected" } else { "disconnected" },
            version: env!("CARGO_PKG_VERSION"),
        }),
    )
}

/// Runs a lightweight HTTP `/healthz` and `/health/live` server for container orchestrators.
pub async fn serve_health(
    pool: PgPool,
    port: u16,
    shutdown: CancellationToken,
) -> anyhow::Result<()> {
    let app = Router::new()
        .route("/healthz", get(healthz_handler))
        .route("/health/live", get(live_handler))
        .with_state(pool);

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("Worker health probe listening on http://0.0.0.0:{port}/healthz");

    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            shutdown.cancelled().await;
        })
        .await?;

    Ok(())
}
