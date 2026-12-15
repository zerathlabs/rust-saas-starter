use utoipa::OpenApi;

use crate::{error, http::cookie::SESSION_COOKIE_NAME, modules};

#[derive(OpenApi)]
#[openapi(
    modifiers(&SecurityAddon),
    paths(
        modules::health::routes::health_check,
        modules::health::routes::liveness_check,
        modules::health::routes::readiness_check,
        modules::auth::routes::register,
        modules::auth::routes::login,
        modules::auth::routes::logout,
        modules::auth::routes::me,
        modules::auth::routes::update_profile,
        modules::auth::routes::change_password,
        modules::auth::routes::resend_verification,
        modules::auth::routes::list_sessions,
        modules::auth::routes::revoke_session,
        modules::auth::routes::revoke_other_sessions,
        modules::auth::routes::verify_email,
        modules::auth::routes::forgot_password,
        modules::auth::routes::reset_password,
    ),
    components(
        schemas(
            modules::auth::dto::RegisterRequest,
            modules::auth::dto::LoginRequest,
            modules::auth::dto::VerifyEmailRequest,
            modules::auth::dto::ForgotPasswordRequest,
            modules::auth::dto::ResetPasswordRequest,
            modules::auth::dto::ChangePasswordRequest,
            modules::auth::dto::UpdateProfileRequest,
            modules::auth::dto::RevokeSessionRequest,
            modules::auth::dto::UserSessionView,
            modules::auth::dto::UserView,
            modules::auth::dto::AuthResponse,
            modules::auth::dto::SessionMeResponse,
            modules::auth::dto::StatusResponse,
            modules::health::routes::HealthResponse,
            modules::health::routes::LivenessResponse,
            error::ErrorResponse,
            error::ErrorDetail,
            error::FieldError,
        )
    ),
    tags(
        (name = "auth", description = "Authentication, email verification, password reset, and session lifecycle"),
        (name = "system", description = "System health and telemetry")
    ),
    info(
        title = "Rust SaaS Starter API",
        version = "0.1.0",
        description = "Modular Axum + SQLx PostgreSQL backend starter"
    )
)]
pub struct ApiDoc;

struct SecurityAddon;

impl utoipa::Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        if let Some(components) = openapi.components.as_mut() {
            components.add_security_scheme(
                "session_cookie",
                utoipa::openapi::security::SecurityScheme::ApiKey(
                    utoipa::openapi::security::ApiKey::Cookie(
                        utoipa::openapi::security::ApiKeyValue::new(SESSION_COOKIE_NAME),
                    ),
                ),
            );
            components.add_security_scheme(
                "bearer_auth",
                utoipa::openapi::security::SecurityScheme::Http(
                    utoipa::openapi::security::Http::new(
                        utoipa::openapi::security::HttpAuthScheme::Bearer,
                    ),
                ),
            );
        }
    }
}
