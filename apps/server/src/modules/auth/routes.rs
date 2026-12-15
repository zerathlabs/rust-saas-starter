use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
    routing::{get, post, put},
};

use crate::{
    error::{AppError, ErrorResponse},
    http::{
        extractors::{
            session::{AuthSession, extract_token_from_headers},
            validated_json::ValidatedJson,
        },
        middleware::extract_header_ip,
    },
    state::AppState,
};

use super::{
    dto::{
        AuthResponse, ChangePasswordRequest, ForgotPasswordRequest, LoginRequest, RegisterRequest,
        ResetPasswordRequest, RevokeSessionRequest, SessionMeResponse, StatusResponse,
        UpdateProfileRequest, UserSessionView, UserView, VerifyEmailRequest,
    },
    service::{AuthService, ClientMetadata},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/register", post(register))
        .route("/login", post(login))
        .route("/logout", post(logout))
        .route("/me", get(me))
        .route("/profile", put(update_profile))
        .route("/change-password", post(change_password))
        .route("/resend-verification", post(resend_verification))
        .route("/sessions", get(list_sessions))
        .route("/revoke-session", post(revoke_session))
        .route("/revoke-other-sessions", post(revoke_other_sessions))
        .route("/verify-email", post(verify_email))
        .route("/forgot-password", post(forgot_password))
        .route("/reset-password", post(reset_password))
}

fn extract_client_metadata(headers: &HeaderMap) -> ClientMetadata {
    let ip_address = extract_header_ip(headers).map(str::to_string);

    let user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|val| val.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    ClientMetadata {
        ip_address,
        user_agent,
    }
}

#[utoipa::path(
    post,
    path = "/api/auth/register",
    request_body = RegisterRequest,
    responses(
        (status = 201, description = "User registered successfully", body = AuthResponse),
        (status = 400, description = "Validation error", body = ErrorResponse),
        (status = 409, description = "Email already registered", body = ErrorResponse)
    ),
    tag = "auth"
)]
async fn register(
    State(state): State<AppState>,
    headers: HeaderMap,
    ValidatedJson(payload): ValidatedJson<RegisterRequest>,
) -> Result<impl IntoResponse, AppError> {
    let meta = extract_client_metadata(&headers);

    let (response, cookie_header) =
        AuthService::register(&state.pool, &state.config, payload, meta).await?;

    let mut response_headers = HeaderMap::new();
    response_headers.insert(header::SET_COOKIE, cookie_header);

    Ok((StatusCode::CREATED, response_headers, Json(response)))
}

#[utoipa::path(
    post,
    path = "/api/auth/login",
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Authenticated successfully", body = AuthResponse),
        (status = 401, description = "Invalid credentials", body = ErrorResponse)
    ),
    tag = "auth"
)]
async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    ValidatedJson(payload): ValidatedJson<LoginRequest>,
) -> Result<impl IntoResponse, AppError> {
    let meta = extract_client_metadata(&headers);

    let (response, cookie_header) =
        AuthService::login(&state.pool, &state.config, payload, meta).await?;

    let mut response_headers = HeaderMap::new();
    response_headers.insert(header::SET_COOKIE, cookie_header);

    Ok((StatusCode::OK, response_headers, Json(response)))
}

#[utoipa::path(
    post,
    path = "/api/auth/logout",
    responses(
        (status = 200, description = "Logged out and cleared session", body = StatusResponse)
    ),
    tag = "auth"
)]
async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, AppError> {
    let raw_token = extract_token_from_headers(&headers);
    let is_production = state.config.environment == "production";
    let clear_cookie =
        AuthService::logout(&state.pool, raw_token.as_deref(), is_production).await?;

    let mut response_headers = HeaderMap::new();
    response_headers.insert(header::SET_COOKIE, clear_cookie);

    Ok((
        StatusCode::OK,
        response_headers,
        Json(StatusResponse {
            status: true,
            message: "Logged out successfully".into(),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/api/auth/me",
    responses(
        (status = 200, description = "Current authenticated user and session", body = SessionMeResponse),
        (status = 401, description = "Unauthorized", body = ErrorResponse)
    ),
    tag = "auth"
)]
async fn me(session: AuthSession) -> Json<SessionMeResponse> {
    Json(AuthService::me(session))
}

#[utoipa::path(
    put,
    path = "/api/auth/profile",
    request_body = UpdateProfileRequest,
    responses(
        (status = 200, description = "Updated user profile", body = UserView),
        (status = 400, description = "Validation error", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = ErrorResponse),
        (status = 409, description = "Phone already in use", body = ErrorResponse)
    ),
    tag = "auth"
)]
async fn update_profile(
    State(state): State<AppState>,
    session: AuthSession,
    ValidatedJson(payload): ValidatedJson<UpdateProfileRequest>,
) -> Result<Json<UserView>, AppError> {
    let updated = AuthService::update_profile(&state.pool, session.user_id, payload).await?;
    Ok(Json(updated))
}

#[utoipa::path(
    post,
    path = "/api/auth/change-password",
    request_body = ChangePasswordRequest,
    responses(
        (status = 200, description = "Password updated", body = StatusResponse),
        (status = 400, description = "Validation error", body = ErrorResponse),
        (status = 401, description = "Unauthorized or incorrect current password", body = ErrorResponse)
    ),
    tag = "auth"
)]
async fn change_password(
    State(state): State<AppState>,
    session: AuthSession,
    ValidatedJson(payload): ValidatedJson<ChangePasswordRequest>,
) -> Result<Json<StatusResponse>, AppError> {
    let resp = AuthService::change_password(&state.pool, &session, payload).await?;
    Ok(Json(resp))
}

#[utoipa::path(
    post,
    path = "/api/auth/resend-verification",
    responses(
        (status = 200, description = "Verification email queued", body = StatusResponse),
        (status = 401, description = "Unauthorized", body = ErrorResponse)
    ),
    tag = "auth"
)]
async fn resend_verification(
    State(state): State<AppState>,
    session: AuthSession,
) -> Result<Json<StatusResponse>, AppError> {
    let resp =
        AuthService::resend_verification(&state.pool, &state.config.app_base_url, &session).await?;
    Ok(Json(resp))
}

#[utoipa::path(
    get,
    path = "/api/auth/sessions",
    responses(
        (status = 200, description = "Active user sessions", body = Vec<UserSessionView>),
        (status = 401, description = "Unauthorized", body = ErrorResponse)
    ),
    tag = "auth"
)]
async fn list_sessions(
    State(state): State<AppState>,
    session: AuthSession,
) -> Result<Json<Vec<UserSessionView>>, AppError> {
    let sessions = AuthService::list_sessions(&state.pool, &session).await?;
    Ok(Json(sessions))
}

#[utoipa::path(
    post,
    path = "/api/auth/revoke-session",
    request_body = RevokeSessionRequest,
    responses(
        (status = 200, description = "Session revoked", body = StatusResponse),
        (status = 400, description = "Cannot revoke current session", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = ErrorResponse),
        (status = 404, description = "Session not found", body = ErrorResponse)
    ),
    tag = "auth"
)]
async fn revoke_session(
    State(state): State<AppState>,
    session: AuthSession,
    ValidatedJson(payload): ValidatedJson<RevokeSessionRequest>,
) -> Result<Json<StatusResponse>, AppError> {
    let resp = AuthService::revoke_session(&state.pool, &session, payload).await?;
    Ok(Json(resp))
}

#[utoipa::path(
    post,
    path = "/api/auth/revoke-other-sessions",
    responses(
        (status = 200, description = "All other sessions revoked", body = StatusResponse),
        (status = 401, description = "Unauthorized", body = ErrorResponse)
    ),
    tag = "auth"
)]
async fn revoke_other_sessions(
    State(state): State<AppState>,
    session: AuthSession,
) -> Result<Json<StatusResponse>, AppError> {
    let resp = AuthService::revoke_other_sessions(&state.pool, &session).await?;
    Ok(Json(resp))
}

#[utoipa::path(
    post,
    path = "/api/auth/verify-email",
    request_body = VerifyEmailRequest,
    responses(
        (status = 200, description = "Email verified", body = StatusResponse),
        (status = 400, description = "Invalid or expired token", body = ErrorResponse)
    ),
    tag = "auth"
)]
async fn verify_email(
    State(state): State<AppState>,
    ValidatedJson(payload): ValidatedJson<VerifyEmailRequest>,
) -> Result<Json<StatusResponse>, AppError> {
    let resp = AuthService::verify_email(&state.pool, payload).await?;
    Ok(Json(resp))
}

#[utoipa::path(
    post,
    path = "/api/auth/forgot-password",
    request_body = ForgotPasswordRequest,
    responses(
        (status = 200, description = "Password reset link queued if account exists", body = StatusResponse),
        (status = 400, description = "Validation error", body = ErrorResponse)
    ),
    tag = "auth"
)]
async fn forgot_password(
    State(state): State<AppState>,
    ValidatedJson(payload): ValidatedJson<ForgotPasswordRequest>,
) -> Result<Json<StatusResponse>, AppError> {
    let resp =
        AuthService::forgot_password(&state.pool, &state.config.app_base_url, payload).await?;
    Ok(Json(resp))
}

#[utoipa::path(
    post,
    path = "/api/auth/reset-password",
    request_body = ResetPasswordRequest,
    responses(
        (status = 200, description = "Password reset successfully", body = StatusResponse),
        (status = 400, description = "Invalid token or validation error", body = ErrorResponse)
    ),
    tag = "auth"
)]
async fn reset_password(
    State(state): State<AppState>,
    ValidatedJson(payload): ValidatedJson<ResetPasswordRequest>,
) -> Result<Json<StatusResponse>, AppError> {
    let resp = AuthService::reset_password(&state.pool, payload).await?;
    Ok(Json(resp))
}
