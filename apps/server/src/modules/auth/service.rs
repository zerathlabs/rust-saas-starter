use axum::http::HeaderValue;
use chrono::{Duration, Utc};
use common::{
    Config,
    utils::{email, password, token},
};
use db::jobs::{EmailJobPayload, enqueue_email_job};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::AppError,
    http::{cookie, extractors::session::AuthSession},
};

use super::{
    dto::{
        AuthResponse, ChangePasswordRequest, ForgotPasswordRequest, LoginRequest, RegisterRequest,
        ResetPasswordRequest, RevokeSessionRequest, SessionMeResponse, StatusResponse,
        UpdateProfileRequest, UserSessionView, UserView, VerifyEmailRequest,
    },
    repo::{AuthRepo, NewSession},
};

const DUMMY_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$ZHVtbXlzYWx0ZHVtbXlzYWx0$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

#[derive(Debug, Default, Clone)]
pub struct ClientMetadata {
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
}

pub struct AuthService;

impl AuthService {
    pub fn generate_session_token() -> String {
        format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
    }

    pub async fn register(
        pool: &PgPool,
        config: &Config,
        req: RegisterRequest,
        meta: ClientMetadata,
    ) -> Result<(AuthResponse, HeaderValue), AppError> {
        let is_production = config.environment == "production";
        let name = req.name.trim();
        if name.is_empty() {
            return Err(AppError::BadRequest("Name cannot be empty".into()));
        }

        let normalized_email = email::normalize_email(&req.email);

        if req.password.len() < 8 {
            return Err(AppError::BadRequest(
                "Password must be at least 8 characters".into(),
            ));
        }

        if AuthRepo::user_exists_by_email(pool, &normalized_email).await? {
            return Err(AppError::Conflict(
                "User with this email already exists".into(),
            ));
        }

        let password_hash = password::hash_password(req.password).await?;
        let phone_opt = req
            .phone
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let mut tx = pool.begin().await?;

        let user_id = Uuid::new_v4();
        AuthRepo::insert_user(
            &mut tx,
            user_id,
            name,
            &normalized_email,
            phone_opt.as_deref(),
            false,
        )
        .await
        .map_err(|err| {
            AppError::conflict_on_unique(err, "User with this email or phone already exists")
        })?;

        AuthRepo::insert_credential_account(&mut tx, user_id, &password_hash).await?;

        let session_token = Self::generate_session_token();
        let token_hash = token::hash_token(&session_token);
        let expires_at = Utc::now() + Duration::days(config.session_expiration_days);

        AuthRepo::insert_session(
            &mut tx,
            NewSession {
                id: Uuid::new_v4(),
                user_id,
                token_hash: &token_hash,
                expires_at,
                ip_address: meta.ip_address.as_deref(),
                user_agent: meta.user_agent.as_deref(),
            },
        )
        .await?;

        let verify_raw_token = Self::generate_session_token();
        let verify_identifier = format!("verify-email:{}", token::hash_token(&verify_raw_token));
        let verify_expires_at = Utc::now() + Duration::hours(24);
        AuthRepo::insert_verification(
            &mut tx,
            &verify_identifier,
            &user_id.to_string(),
            verify_expires_at,
        )
        .await?;

        let verification_url = format!(
            "{}/verify-email?token={verify_raw_token}",
            config.app_base_url
        );
        enqueue_email_job(
            &mut tx,
            &EmailJobPayload::VerifyEmail {
                to: normalized_email.clone(),
                recipient_name: name.to_string(),
                verification_url,
                expires_minutes: 24 * 60,
            },
        )
        .await?;

        tx.commit().await?;

        let cookie_header = cookie::build_session_cookie(
            &session_token,
            config.session_expiration_days,
            is_production,
        )?;

        Ok((
            AuthResponse {
                status: true,
                token: session_token,
                user: UserView {
                    id: user_id,
                    name: name.to_string(),
                    email: normalized_email,
                    phone: phone_opt,
                    email_verified: false,
                },
            },
            cookie_header,
        ))
    }

    pub async fn login(
        pool: &PgPool,
        config: &Config,
        req: LoginRequest,
        meta: ClientMetadata,
    ) -> Result<(AuthResponse, HeaderValue), AppError> {
        let is_production = config.environment == "production";
        let normalized_email = email::normalize_email(&req.email);
        let account = AuthRepo::find_login_account(pool, &normalized_email).await?;

        let Some(acc) = account else {
            let _ = password::verify_password(req.password, DUMMY_HASH.to_string()).await;
            return Err(AppError::invalid_credentials());
        };

        let valid = password::verify_password(req.password, acc.password_hash).await?;
        if !valid {
            return Err(AppError::invalid_credentials());
        }

        let session_token = Self::generate_session_token();
        let token_hash = token::hash_token(&session_token);
        let expires_at = Utc::now() + Duration::days(config.session_expiration_days);

        let mut conn = pool.acquire().await?;
        AuthRepo::insert_session(
            &mut conn,
            NewSession {
                id: Uuid::new_v4(),
                user_id: acc.user_id,
                token_hash: &token_hash,
                expires_at,
                ip_address: meta.ip_address.as_deref(),
                user_agent: meta.user_agent.as_deref(),
            },
        )
        .await?;

        let cookie_header = cookie::build_session_cookie(
            &session_token,
            config.session_expiration_days,
            is_production,
        )?;

        Ok((
            AuthResponse {
                status: true,
                token: session_token,
                user: UserView {
                    id: acc.user_id,
                    name: acc.name,
                    email: acc.email,
                    phone: acc.phone,
                    email_verified: acc.email_verified,
                },
            },
            cookie_header,
        ))
    }

    pub async fn logout(
        pool: &PgPool,
        raw_token: Option<&str>,
        is_production: bool,
    ) -> Result<HeaderValue, AppError> {
        if let Some(tok) = raw_token {
            let token_hash = token::hash_token(tok);
            AuthRepo::delete_session_by_hash(pool, &token_hash).await?;
        }
        Ok(cookie::build_clear_session_cookie(is_production))
    }

    pub fn me(session: AuthSession) -> SessionMeResponse {
        SessionMeResponse {
            status: true,
            session_id: session.session_id,
            user: UserView {
                id: session.user_id,
                name: session.user_name,
                email: session.user_email,
                phone: session.user_phone,
                email_verified: session.email_verified,
            },
        }
    }

    pub async fn update_profile(
        pool: &PgPool,
        user_id: Uuid,
        req: UpdateProfileRequest,
    ) -> Result<UserView, AppError> {
        let name = req.name.trim();
        if name.is_empty() {
            return Err(AppError::BadRequest("Name cannot be empty".into()));
        }

        let phone_opt = req
            .phone
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let updated = AuthRepo::update_profile(pool, user_id, name, phone_opt.as_deref())
            .await
            .map_err(|err| {
                AppError::conflict_on_unique(err, "Phone number is already registered")
            })?;

        Ok(UserView {
            id: updated.id,
            name: updated.name,
            email: updated.email,
            phone: updated.phone,
            email_verified: updated.email_verified,
        })
    }

    pub async fn change_password(
        pool: &PgPool,
        session: &AuthSession,
        req: ChangePasswordRequest,
    ) -> Result<StatusResponse, AppError> {
        let current_hash = AuthRepo::find_credential_password_hash(pool, session.user_id)
            .await?
            .ok_or_else(|| {
                AppError::BadRequest("Password login is not enabled for this account".into())
            })?;

        let valid = password::verify_password(req.current_password, current_hash).await?;
        if !valid {
            return Err(AppError::Unauthorized(
                "Current password is incorrect".into(),
            ));
        }

        if req.new_password.len() < 8 {
            return Err(AppError::BadRequest(
                "New password must be at least 8 characters".into(),
            ));
        }

        let new_hash = password::hash_password(req.new_password).await?;
        let mut tx = pool.begin().await?;
        AuthRepo::update_credential_password(&mut tx, session.user_id, &new_hash).await?;

        let mut revoked_count = 0_u64;
        if req.revoke_other_sessions.unwrap_or(true) {
            revoked_count =
                AuthRepo::delete_other_sessions(&mut tx, session.user_id, session.session_id)
                    .await?;
        }
        tx.commit().await?;

        let message = if revoked_count > 0 {
            format!("Password updated and {revoked_count} other session(s) signed out")
        } else {
            "Password updated successfully".to_string()
        };

        Ok(StatusResponse {
            status: true,
            message,
        })
    }

    pub async fn list_sessions(
        pool: &PgPool,
        session: &AuthSession,
    ) -> Result<Vec<UserSessionView>, AppError> {
        let rows = AuthRepo::list_active_sessions(pool, session.user_id).await?;
        Ok(rows
            .into_iter()
            .map(|row| UserSessionView {
                id: row.id,
                ip_address: row.ip_address,
                user_agent: row.user_agent,
                is_current: row.id == session.session_id,
                created_at: row.created_at,
                expires_at: row.expires_at,
            })
            .collect())
    }

    pub async fn revoke_session(
        pool: &PgPool,
        session: &AuthSession,
        req: RevokeSessionRequest,
    ) -> Result<StatusResponse, AppError> {
        if req.session_id == session.session_id {
            return Err(AppError::BadRequest(
                "Use logout to end your current session".into(),
            ));
        }

        let deleted =
            AuthRepo::delete_session_for_user(pool, req.session_id, session.user_id).await?;
        if deleted == 0 {
            return Err(AppError::NotFound("Session not found".into()));
        }

        Ok(StatusResponse {
            status: true,
            message: "Session revoked".into(),
        })
    }

    pub async fn revoke_other_sessions(
        pool: &PgPool,
        session: &AuthSession,
    ) -> Result<StatusResponse, AppError> {
        let mut conn = pool.acquire().await?;
        let deleted =
            AuthRepo::delete_other_sessions(&mut conn, session.user_id, session.session_id).await?;

        Ok(StatusResponse {
            status: true,
            message: format!("Signed out {deleted} other session(s)"),
        })
    }

    pub async fn resend_verification(
        pool: &PgPool,
        app_base_url: &str,
        session: &AuthSession,
    ) -> Result<StatusResponse, AppError> {
        let Some((name, user_email, email_verified)) =
            AuthRepo::find_user_for_verification(pool, session.user_id).await?
        else {
            return Err(AppError::NotFound("User not found".into()));
        };

        if email_verified {
            return Ok(StatusResponse {
                status: true,
                message: "Email is already verified".into(),
            });
        }

        let raw_token = Self::generate_session_token();
        let identifier = format!("verify-email:{}", token::hash_token(&raw_token));
        let expires_at = Utc::now() + Duration::hours(24);

        let mut tx = pool.begin().await?;
        AuthRepo::delete_verifications_matching(
            &mut tx,
            "verify-email:",
            &session.user_id.to_string(),
        )
        .await?;
        AuthRepo::insert_verification(
            &mut tx,
            &identifier,
            &session.user_id.to_string(),
            expires_at,
        )
        .await?;

        let verification_url = format!("{app_base_url}/verify-email?token={raw_token}");
        enqueue_email_job(
            &mut tx,
            &EmailJobPayload::VerifyEmail {
                to: user_email,
                recipient_name: name,
                verification_url,
                expires_minutes: 24 * 60,
            },
        )
        .await?;

        tx.commit().await?;

        Ok(StatusResponse {
            status: true,
            message: "Verification email queued".into(),
        })
    }

    pub async fn verify_email(
        pool: &PgPool,
        req: VerifyEmailRequest,
    ) -> Result<StatusResponse, AppError> {
        let raw_token = req.token.trim();
        let identifier = format!("verify-email:{}", token::hash_token(raw_token));

        let mut tx = pool.begin().await?;
        let user_id_str = AuthRepo::consume_verification(&mut tx, &identifier)
            .await?
            .ok_or_else(|| {
                AppError::BadRequest("Verification token is invalid or has expired".into())
            })?;

        let user_id = Uuid::parse_str(&user_id_str)
            .map_err(|_| AppError::Internal(anyhow::anyhow!("Corrupt verification user ID")))?;

        AuthRepo::mark_email_verified(&mut tx, user_id).await?;
        tx.commit().await?;

        Ok(StatusResponse {
            status: true,
            message: "Email address verified successfully".into(),
        })
    }

    pub async fn forgot_password(
        pool: &PgPool,
        app_base_url: &str,
        req: ForgotPasswordRequest,
    ) -> Result<StatusResponse, AppError> {
        let normalized_email = email::normalize_email(&req.email);

        if let Some(user) = AuthRepo::find_user_by_email(pool, &normalized_email).await? {
            let raw_token = Self::generate_session_token();
            let identifier = format!("reset-password:{}", token::hash_token(&raw_token));
            let expires_at = Utc::now() + Duration::hours(1);

            let mut tx = pool.begin().await?;
            AuthRepo::delete_verifications_matching(
                &mut tx,
                "reset-password:",
                &user.id.to_string(),
            )
            .await?;
            AuthRepo::insert_verification(&mut tx, &identifier, &user.id.to_string(), expires_at)
                .await?;

            let reset_url = format!("{app_base_url}/reset-password?token={raw_token}");
            enqueue_email_job(
                &mut tx,
                &EmailJobPayload::ResetPassword {
                    to: user.email,
                    recipient_name: user.name,
                    reset_url,
                    expires_minutes: 60,
                },
            )
            .await?;

            tx.commit().await?;
        }

        Ok(StatusResponse {
            status: true,
            message: "If an account exists for that email, a password reset link has been queued"
                .into(),
        })
    }

    pub async fn reset_password(
        pool: &PgPool,
        req: ResetPasswordRequest,
    ) -> Result<StatusResponse, AppError> {
        if req.new_password.len() < 8 {
            return Err(AppError::BadRequest(
                "Password must be at least 8 characters".into(),
            ));
        }

        let raw_token = req.token.trim();
        let identifier = format!("reset-password:{}", token::hash_token(raw_token));
        let new_hash = password::hash_password(req.new_password).await?;

        let mut tx = pool.begin().await?;
        let user_id_str = AuthRepo::consume_verification(&mut tx, &identifier)
            .await?
            .ok_or_else(|| {
                AppError::BadRequest("Password reset token is invalid or has expired".into())
            })?;

        let user_id = Uuid::parse_str(&user_id_str)
            .map_err(|_| AppError::Internal(anyhow::anyhow!("Corrupt reset user ID")))?;

        let updated = AuthRepo::update_credential_password(&mut tx, user_id, &new_hash).await?;
        if updated == 0 {
            AuthRepo::insert_credential_account(&mut tx, user_id, &new_hash).await?;
        }

        AuthRepo::delete_all_user_sessions(&mut tx, user_id).await?;
        tx.commit().await?;

        Ok(StatusResponse {
            status: true,
            message: "Password reset successfully. Please log in with your new password".into(),
        })
    }
}
