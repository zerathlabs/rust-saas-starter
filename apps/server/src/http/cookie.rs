use axum::http::header::HeaderValue;

use crate::error::AppError;

pub const SESSION_COOKIE_NAME: &str = "app_session";

pub fn build_session_cookie(
    token: &str,
    max_age_days: i64,
    is_production: bool,
) -> Result<HeaderValue, AppError> {
    let max_age_secs = max_age_days * 24 * 60 * 60;
    let secure_flag = if is_production { "; Secure" } else { "" };

    let cookie_str = format!(
        "{SESSION_COOKIE_NAME}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={max_age_secs}{secure_flag}"
    );

    HeaderValue::from_str(&cookie_str)
        .map_err(|_| AppError::Internal(anyhow::anyhow!("Failed to encode session cookie header")))
}

pub fn build_clear_session_cookie(is_production: bool) -> HeaderValue {
    if is_production {
        HeaderValue::from_static("app_session=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0; Secure")
    } else {
        HeaderValue::from_static("app_session=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0")
    }
}
