use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use chrono::{Duration, Utc};
use common::{Config, EmailConfig, utils::token};
use db::jobs::JOB_TYPE_SEND_EMAIL;
use serde_json::{Value, json};
use server::{create_router, state::AppState};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

async fn setup_app() -> Result<(Router, PgPool), Box<dyn std::error::Error>> {
    let database_url = std::env::var("TEST_DATABASE_URL")
        .or_else(|_| std::env::var("DATABASE_URL"))
        .map_err(|_| "Set TEST_DATABASE_URL or DATABASE_URL to run integration tests")?;

    let config = Config {
        port: 8080,
        host: "127.0.0.1".to_string(),
        environment: "test".to_string(),
        run_migrations: false,
        database_url,
        database_max_connections: 5,
        database_min_connections: 1,
        database_acquire_timeout_secs: 10,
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
    };

    let pool = db::connect(&config).await?;
    db::migrate(&pool).await?;

    let state = AppState {
        pool: pool.clone(),
        config: Arc::new(config),
    };

    Ok((create_router(state), pool))
}

async fn json_request(
    app: &Router,
    method: &str,
    uri: &str,
    bearer_token: Option<&str>,
    payload: Option<Value>,
) -> Result<(StatusCode, Value), Box<dyn std::error::Error>> {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = bearer_token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {tok}"));
    }

    let body = match payload {
        Some(val) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(val.to_string())
        }
        None => Body::empty(),
    };

    let response = app.clone().oneshot(builder.body(body)?).await?;
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024).await?;
    let parsed = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes)?
    };
    Ok((status, parsed))
}

#[tokio::test]
#[ignore = "requires live PostgreSQL (set TEST_DATABASE_URL)"]
async fn register_enqueues_email_outbox_and_lifecycle_works()
-> Result<(), Box<dyn std::error::Error>> {
    let (app, pool) = setup_app().await?;
    let suffix = Uuid::new_v4().simple().to_string();
    let email = format!("starter-{suffix}@example.com");

    let (status, reg) = json_request(
        &app,
        "POST",
        "/api/auth/register",
        None,
        Some(json!({
            "name": "Starter User",
            "email": email,
            "password": "strongpassword1"
        })),
    )
    .await?;
    assert_eq!(status, StatusCode::CREATED);
    let bearer = reg["token"].as_str().ok_or("missing session token")?;
    let user_id = Uuid::parse_str(reg["user"]["id"].as_str().ok_or("missing user id")?)?;

    // Verify transactional outbox job was queued for this user's email
    let queued_jobs = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM background_job WHERE job_type = $1 AND status = 'pending' AND payload->>'to' = $2",
    )
    .bind(JOB_TYPE_SEND_EMAIL)
    .bind(&email)
    .fetch_one(&pool)
    .await?;
    assert_eq!(queued_jobs, 1);

    // Update profile & check /me
    let (profile_status, updated_profile) = json_request(
        &app,
        "PUT",
        "/api/auth/profile",
        Some(bearer),
        Some(json!({
            "name": "Updated Starter",
            "phone": "+919876543210"
        })),
    )
    .await?;
    assert_eq!(profile_status, StatusCode::OK);
    assert_eq!(updated_profile["name"], "Updated Starter");

    let (me_status, me_body) =
        json_request(&app, "GET", "/api/auth/me", Some(bearer), None).await?;
    assert_eq!(me_status, StatusCode::OK);
    assert_eq!(me_body["user"]["id"], user_id.to_string());

    // Simulate verification & password reset revoking prior sessions
    let verify_raw = format!("verify_{suffix}_0123456789abcdef");
    let verify_id = format!("verify-email:{}", token::hash_token(&verify_raw));
    sqlx::query(
        "INSERT INTO verification (id, identifier, value, expires_at) VALUES ($1, $2, $3, $4)",
    )
    .bind(Uuid::new_v4())
    .bind(&verify_id)
    .bind(user_id.to_string())
    .bind(Utc::now() + Duration::hours(1))
    .execute(&pool)
    .await?;

    let (v_status, _) = json_request(
        &app,
        "POST",
        "/api/auth/verify-email",
        None,
        Some(json!({ "token": verify_raw })),
    )
    .await?;
    assert_eq!(v_status, StatusCode::OK);

    let reset_raw = format!("reset_{suffix}_0123456789abcdef");
    let reset_id = format!("reset-password:{}", token::hash_token(&reset_raw));
    sqlx::query(
        "INSERT INTO verification (id, identifier, value, expires_at) VALUES ($1, $2, $3, $4)",
    )
    .bind(Uuid::new_v4())
    .bind(&reset_id)
    .bind(user_id.to_string())
    .bind(Utc::now() + Duration::hours(1))
    .execute(&pool)
    .await?;

    let (r_status, _) = json_request(
        &app,
        "POST",
        "/api/auth/reset-password",
        None,
        Some(json!({
            "token": reset_raw,
            "new_password": "newstrongpassword9"
        })),
    )
    .await?;
    assert_eq!(r_status, StatusCode::OK);

    // Old session should now be revoked
    let (old_me_status, _) = json_request(&app, "GET", "/api/auth/me", Some(bearer), None).await?;
    assert_eq!(old_me_status, StatusCode::UNAUTHORIZED);

    // New password logs in cleanly
    let (login_status, login_body) = json_request(
        &app,
        "POST",
        "/api/auth/login",
        None,
        Some(json!({
            "email": email,
            "password": "newstrongpassword9"
        })),
    )
    .await?;
    assert_eq!(login_status, StatusCode::OK);
    assert_eq!(login_body["user"]["email_verified"], true);

    Ok(())
}
