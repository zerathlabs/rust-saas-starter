use std::sync::Arc;

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use common::{Config, EmailConfig};
use serde_json::Value;
use server::{create_router, state::AppState};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;

fn test_state() -> Result<AppState, Box<dyn std::error::Error>> {
    let pool = PgPoolOptions::new().connect_lazy("postgres://localhost:5432/app_test")?;
    let config = Arc::new(Config {
        port: 8080,
        host: "0.0.0.0".to_string(),
        environment: "test".to_string(),
        run_migrations: false,
        database_url: "postgres://localhost:5432/app_test".to_string(),
        database_max_connections: 5,
        database_min_connections: 1,
        database_acquire_timeout_secs: 5,
        database_idle_timeout_secs: 60,
        database_max_lifetime_secs: 300,
        session_expiration_days: 7,
        cors_origin: "*".to_string(),
        app_base_url: "http://localhost:3000".to_string(),
        metrics_token: None,
        worker_job_poll_secs: 5,
        worker_cleanup_secs: 3600,
        worker_health_port: 8082,
        email: EmailConfig::default(),
    });
    Ok(AppState { pool, config })
}

#[tokio::test]
async fn health_live_returns_200_with_security_and_request_id_headers()
-> Result<(), Box<dyn std::error::Error>> {
    let app = create_router(test_state()?);
    let response = app
        .oneshot(Request::builder().uri("/health/live").body(Body::empty())?)
        .await?;

    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers().contains_key("x-request-id"));
    assert_eq!(
        response
            .headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(
        response
            .headers()
            .get(header::X_FRAME_OPTIONS)
            .and_then(|v| v.to_str().ok()),
        Some("DENY")
    );
    Ok(())
}

#[tokio::test]
async fn openapi_json_and_docs_return_200() -> Result<(), Box<dyn std::error::Error>> {
    let app = create_router(test_state()?);
    let spec_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/openapi.json")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(spec_resp.status(), StatusCode::OK);

    let body = axum::body::to_bytes(spec_resp.into_body(), 1024 * 1024).await?;
    let json: Value = serde_json::from_slice(&body)?;
    assert!(json["paths"]["/api/auth/register"].is_object());
    assert!(json["paths"]["/api/auth/login"].is_object());
    assert!(json["paths"]["/api/auth/me"].is_object());
    assert!(json["paths"]["/health/live"].is_object());

    let docs_resp = app
        .oneshot(Request::builder().uri("/docs").body(Body::empty())?)
        .await?;
    assert_eq!(docs_resp.status(), StatusCode::OK);
    Ok(())
}

#[tokio::test]
async fn csrf_blocks_cross_site_post_and_navigation_requests()
-> Result<(), Box<dyn std::error::Error>> {
    let app = create_router(test_state()?);
    let cookie_post = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header(header::COOKIE, "app_session=dummy_token")
                .header("sec-fetch-site", "cross-site")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"email":"a@b.com","password":"password123"}"#,
                ))?,
        )
        .await?;
    assert_eq!(cookie_post.status(), StatusCode::FORBIDDEN);

    let nav_post = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("sec-fetch-site", "cross-site")
                .header("sec-fetch-mode", "navigate")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"email":"a@b.com","password":"password123"}"#,
                ))?,
        )
        .await?;
    assert_eq!(nav_post.status(), StatusCode::FORBIDDEN);
    Ok(())
}

#[tokio::test]
async fn csrf_blocks_untrusted_origin_when_fetch_metadata_absent()
-> Result<(), Box<dyn std::error::Error>> {
    let pool = PgPoolOptions::new().connect_lazy("postgres://localhost:5432/app_test")?;
    let mut cfg = (*test_state()?.config).clone();
    cfg.cors_origin = "https://app.example.com".to_string();

    let app = create_router(AppState {
        pool,
        config: Arc::new(cfg),
    });

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/logout")
                .header(header::COOKIE, "app_session=dummy_token")
                .header(header::ORIGIN, "https://evil.example.com")
                .body(Body::empty())?,
        )
        .await?;

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    Ok(())
}

#[tokio::test]
async fn metrics_endpoint_enforces_bearer_token_when_configured()
-> Result<(), Box<dyn std::error::Error>> {
    let pool = PgPoolOptions::new().connect_lazy("postgres://localhost:5432/app_test")?;
    let mut cfg = (*test_state()?.config).clone();
    cfg.metrics_token = Some("super-secret-scrape-token".to_string());

    let app = create_router(AppState {
        pool,
        config: Arc::new(cfg),
    });

    let unauth = app
        .clone()
        .oneshot(Request::builder().uri("/metrics").body(Body::empty())?)
        .await?;
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    let auth = app
        .oneshot(
            Request::builder()
                .uri("/metrics")
                .header(header::AUTHORIZATION, "Bearer super-secret-scrape-token")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(auth.status(), StatusCode::OK);
    Ok(())
}

#[tokio::test]
async fn validated_json_returns_structured_400_on_invalid_register()
-> Result<(), Box<dyn std::error::Error>> {
    let app = create_router(test_state()?);
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"name":"A","email":"bad","password":"123"}"#))?,
        )
        .await?;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = axum::body::to_bytes(response.into_body(), 1024 * 64).await?;
    let json: Value = serde_json::from_slice(&body)?;
    assert_eq!(json["status"], false);
    assert_eq!(json["error"]["code"], "VALIDATION_ERROR");
    Ok(())
}

#[tokio::test]
async fn forgot_password_enforces_strict_rate_limit() -> Result<(), Box<dyn std::error::Error>> {
    let app = create_router(test_state()?);

    for _ in 0..3 {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/forgot-password")
                    .header("x-real-ip", "198.51.100.10")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"email":"invalid"}"#))?,
            )
            .await?;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }

    let blocked = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/forgot-password")
                .header("x-real-ip", "198.51.100.10")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"email":"invalid"}"#))?,
        )
        .await?;
    assert_eq!(blocked.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(blocked.headers().contains_key(header::RETRY_AFTER));
    Ok(())
}

#[tokio::test]
async fn protected_auth_routes_require_session() -> Result<(), Box<dyn std::error::Error>> {
    let app = create_router(test_state()?);

    for (method, path) in [
        ("GET", "/api/auth/me"),
        ("PUT", "/api/auth/profile"),
        ("POST", "/api/auth/change-password"),
        ("POST", "/api/auth/resend-verification"),
        ("GET", "/api/auth/sessions"),
        ("POST", "/api/auth/revoke-session"),
        ("POST", "/api/auth/revoke-other-sessions"),
    ] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .body(Body::empty())?,
            )
            .await?;
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    Ok(())
}
