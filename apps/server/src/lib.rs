use std::time::Duration;

use axum::{
    Json, Router,
    extract::DefaultBodyLimit,
    http::{HeaderValue, Method, StatusCode, header},
    routing::get,
};
use tower_http::{
    cors::{AllowOrigin, CorsLayer},
    timeout::TimeoutLayer,
    trace::TraceLayer,
};
use utoipa::OpenApi;
use utoipa_scalar::{Scalar, Servable};

pub mod error;
pub mod http;
pub mod modules;
pub mod observability;
pub mod openapi;
pub mod shared;
pub mod state;

use crate::{
    http::middleware::{RateLimitConfig, RateLimiter, request_id_layer, security_headers},
    openapi::ApiDoc,
    state::AppState,
};

/// Builds the Axum router with all API routes, OpenAPI docs, and middleware layers.
pub fn create_router(state: AppState) -> Router {
    let _ = telemetry::prometheus_handle();
    let is_production = state.config.environment == "production";
    let cors = build_cors_layer(&state.config.cors_origin, is_production);
    let rate_limiter = RateLimiter::new(RateLimitConfig::api_defaults());
    let openapi_doc = ApiDoc::openapi();
    let (set_request_id, propagate_request_id) = request_id_layer();

    Router::new()
        .merge(Scalar::with_url("/docs", openapi_doc.clone()))
        .route(
            "/openapi.json",
            get({
                let doc = openapi_doc.clone();
                move || async move { Json(doc) }
            }),
        )
        .route("/metrics", get(observability::metrics_handler))
        .merge(modules::health::routes::router())
        .nest("/api/auth", modules::auth::routes::router())
        .route_layer(axum::middleware::from_fn(
            observability::http_metrics_middleware,
        ))
        .layer(axum::middleware::from_fn(move |req, next| {
            let limiter = rate_limiter.clone();
            async move { http::middleware::rate_limit_middleware(limiter, req, next).await }
        }))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            http::middleware::csrf_middleware,
        ))
        .layer(axum::middleware::from_fn(security_headers))
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(30),
        ))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .layer(propagate_request_id)
        .layer(set_request_id)
        .with_state(state)
}

fn build_cors_layer(cors_origin: &str, is_production: bool) -> CorsLayer {
    let base = CorsLayer::new()
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE, header::ACCEPT])
        .allow_credentials(true);

    if cors_origin == "*" {
        if is_production {
            tracing::warn!(
                "CORS_ORIGIN='*' is unsafe with allow_credentials in production; blocking cross-origin credentialed requests until explicit origins are configured."
            );
            base.allow_origin(AllowOrigin::list(Vec::<HeaderValue>::new()))
        } else {
            base.allow_origin(AllowOrigin::predicate(|_, _| true))
        }
    } else {
        let origins: Vec<HeaderValue> = cors_origin
            .split(',')
            .filter_map(|s| s.trim().parse::<HeaderValue>().ok())
            .collect();
        base.allow_origin(origins)
    }
}
