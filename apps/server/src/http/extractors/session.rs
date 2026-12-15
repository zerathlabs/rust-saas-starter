use axum::{
    extract::{FromRef, FromRequestParts},
    http::{HeaderMap, header, request::Parts},
};
use sqlx::FromRow;
use uuid::Uuid;

use crate::{error::AppError, http::cookie::SESSION_COOKIE_NAME, state::AppState};

#[derive(Debug, Clone)]
pub struct AuthSession {
    pub session_id: Uuid,
    pub user_id: Uuid,
    pub user_email: String,
    pub user_name: String,
    pub user_phone: Option<String>,
    pub email_verified: bool,
}

#[derive(Debug, FromRow)]
struct SessionLookupRow {
    session_id: Uuid,
    user_id: Uuid,
    user_email: String,
    user_name: String,
    user_phone: Option<String>,
    email_verified: bool,
}

impl<S> FromRequestParts<S> for AuthSession
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);

        let token = extract_token_from_headers(&parts.headers).ok_or_else(|| {
            AppError::Unauthorized("Missing session token in cookie or Authorization header".into())
        })?;

        let token_hash = common::utils::token::hash_token(&token);

        let row = sqlx::query_as::<_, SessionLookupRow>(
            r#"
            SELECT
                s.id AS session_id,
                u.id AS user_id,
                u.email::text AS user_email,
                u.name AS user_name,
                u.phone AS user_phone,
                u.email_verified AS email_verified
            FROM session s
            JOIN "user" u ON s.user_id = u.id
            WHERE s.token = $1
              AND s.expires_at > now()
            "#,
        )
        .bind(&token_hash)
        .fetch_optional(&app_state.pool)
        .await
        .map_err(AppError::Database)?
        .ok_or_else(|| AppError::Unauthorized("Invalid or expired session token".into()))?;

        Ok(AuthSession {
            session_id: row.session_id,
            user_id: row.user_id,
            user_email: row.user_email,
            user_name: row.user_name,
            user_phone: row.user_phone,
            email_verified: row.email_verified,
        })
    }
}

pub async fn resolve_optional_user_id(pool: &sqlx::PgPool, headers: &HeaderMap) -> Option<Uuid> {
    let token = extract_token_from_headers(headers)?;
    let token_hash = common::utils::token::hash_token(&token);

    sqlx::query_scalar::<_, Uuid>(
        r#"
        SELECT user_id
        FROM session
        WHERE token = $1
          AND expires_at > now()
        "#,
    )
    .bind(&token_hash)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
}

pub fn extract_token_from_headers(headers: &HeaderMap) -> Option<String> {
    let cookie_prefix = format!("{SESSION_COOKIE_NAME}=");

    if let Some(cookie_str) = headers.get(header::COOKIE).and_then(|h| h.to_str().ok()) {
        for part in cookie_str.split(';') {
            let trimmed = part.trim();
            if let Some(val) = trimmed.strip_prefix(&cookie_prefix)
                && !val.is_empty()
            {
                return Some(val.to_string());
            }
        }
    }

    if let Some(auth_str) = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        && let Some(token) = auth_str.strip_prefix("Bearer ")
        && !token.trim().is_empty()
    {
        return Some(token.trim().to_string());
    }

    None
}
