use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;
use validator::Validate;

#[derive(Debug, Clone, Deserialize, ToSchema, Validate)]
pub struct RegisterRequest {
    #[validate(length(min = 2, max = 100))]
    pub name: String,
    #[validate(email)]
    pub email: String,
    #[validate(length(min = 8, max = 128))]
    pub password: String,
    #[validate(length(min = 7, max = 20))]
    pub phone: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema, Validate)]
pub struct LoginRequest {
    #[validate(email)]
    pub email: String,
    #[validate(length(min = 1, max = 128))]
    pub password: String,
}

#[derive(Debug, Clone, Deserialize, ToSchema, Validate)]
pub struct VerifyEmailRequest {
    #[validate(length(min = 16, max = 256))]
    #[schema(min_length = 16, max_length = 256)]
    pub token: String,
}

#[derive(Debug, Clone, Deserialize, ToSchema, Validate)]
pub struct ForgotPasswordRequest {
    #[validate(email)]
    pub email: String,
}

#[derive(Debug, Clone, Deserialize, ToSchema, Validate)]
pub struct ResetPasswordRequest {
    #[validate(length(min = 16, max = 256))]
    #[schema(min_length = 16, max_length = 256)]
    pub token: String,
    #[validate(length(min = 8, max = 128))]
    #[schema(min_length = 8, max_length = 128)]
    pub new_password: String,
}

#[derive(Debug, Clone, Deserialize, ToSchema, Validate)]
pub struct ChangePasswordRequest {
    #[validate(length(min = 1, max = 128))]
    pub current_password: String,
    #[validate(length(min = 8, max = 128))]
    #[schema(min_length = 8, max_length = 128)]
    pub new_password: String,
    pub revoke_other_sessions: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, ToSchema, Validate)]
pub struct UpdateProfileRequest {
    #[validate(length(min = 2, max = 100))]
    pub name: String,
    #[validate(length(min = 7, max = 20))]
    pub phone: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema, Validate)]
pub struct RevokeSessionRequest {
    pub session_id: Uuid,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct UserSessionView {
    pub id: Uuid,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub is_current: bool,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct UserView {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub phone: Option<String>,
    pub email_verified: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AuthResponse {
    pub status: bool,
    pub token: String,
    pub user: UserView,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SessionMeResponse {
    pub status: bool,
    pub session_id: Uuid,
    pub user: UserView,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct StatusResponse {
    pub status: bool,
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_request_validates_fields() {
        let valid = RegisterRequest {
            name: "Ananya Rao".into(),
            email: "ananya@example.com".into(),
            password: "strongpassword1".into(),
            phone: Some("+919876543210".into()),
        };
        assert!(valid.validate().is_ok());

        let invalid = RegisterRequest {
            name: "A".into(),
            email: "invalid-email".into(),
            password: "short".into(),
            phone: Some("123".into()),
        };
        let Err(errs) = invalid.validate() else {
            panic!("expected invalid RegisterRequest to fail validation");
        };
        let field_errors = errs.field_errors();
        assert!(field_errors.contains_key("name"));
        assert!(field_errors.contains_key("email"));
        assert!(field_errors.contains_key("password"));
        assert!(field_errors.contains_key("phone"));
    }

    #[test]
    fn verify_forgot_and_reset_password_requests_validate() {
        assert!(
            VerifyEmailRequest {
                token: "short".into()
            }
            .validate()
            .is_err()
        );
        assert!(
            ForgotPasswordRequest {
                email: "bad-email".into()
            }
            .validate()
            .is_err()
        );
        assert!(
            ResetPasswordRequest {
                token: "0123456789abcdef0123456789abcdef".into(),
                new_password: "short".into(),
            }
            .validate()
            .is_err()
        );
        assert!(
            ResetPasswordRequest {
                token: "0123456789abcdef0123456789abcdef".into(),
                new_password: "newstrongpassword1".into(),
            }
            .validate()
            .is_ok()
        );
    }
}
