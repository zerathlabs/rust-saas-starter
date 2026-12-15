use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use thiserror::Error;
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FieldError {
    pub field: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorDetail {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<Vec<FieldError>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorResponse {
    pub status: bool,
    pub error: ErrorDetail,
}

#[allow(dead_code)]
#[derive(Debug, Error)]
pub enum AppError {
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("Validation error: {0}")]
    Validation(#[from] validator::ValidationErrors),

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Unauthorized: {0}")]
    Unauthorized(String),

    #[error("Forbidden: {0}")]
    Forbidden(String),

    #[error("Bad request: {0}")]
    BadRequest(String),

    #[error("Conflict: {0}")]
    Conflict(String),

    #[error("Too many requests: {0}")]
    TooManyRequests(String),

    #[error("Internal error: {0}")]
    Internal(#[from] anyhow::Error),
}

impl AppError {
    /// Maps a PostgreSQL unique-constraint violation (`23505`) into `AppError::Conflict`.
    pub fn conflict_on_unique(err: sqlx::Error, message: impl Into<String>) -> Self {
        if let sqlx::Error::Database(db_err) = &err
            && db_err.code().as_deref() == Some("23505")
        {
            return Self::Conflict(message.into());
        }
        Self::Database(err)
    }

    pub fn invalid_credentials() -> Self {
        Self::Unauthorized("Invalid email or password".into())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, code, message, errors) = match &self {
            AppError::Database(sqlx::Error::RowNotFound) => (
                StatusCode::NOT_FOUND,
                "NOT_FOUND",
                "Resource not found.".to_string(),
                None,
            ),
            AppError::Database(sqlx::Error::Database(db_err)) => {
                let sql_code = db_err.code();
                match sql_code.as_deref() {
                    Some("23505") => (
                        StatusCode::CONFLICT,
                        "CONFLICT",
                        db_err.constraint().map_or_else(
                            || "Resource already exists.".to_string(),
                            |c| format!("Resource already exists ({c})."),
                        ),
                        None,
                    ),
                    Some("23503") => (
                        StatusCode::BAD_REQUEST,
                        "INVALID_REFERENCE",
                        "Referenced resource does not exist.".to_string(),
                        None,
                    ),
                    Some("23514") => (
                        StatusCode::BAD_REQUEST,
                        "VALIDATION_ERROR",
                        db_err.constraint().map_or_else(
                            || "Input violates a field constraint.".to_string(),
                            |c| format!("Input violates field constraint ({c})."),
                        ),
                        None,
                    ),
                    _ => {
                        tracing::error!("Database query failed: {:?}", db_err);
                        (
                            StatusCode::INTERNAL_SERVER_ERROR,
                            "DATABASE_ERROR",
                            "A database operation failed.".to_string(),
                            None,
                        )
                    }
                }
            }
            AppError::Database(err) => {
                tracing::error!("Database query failed: {:?}", err);
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "DATABASE_ERROR",
                    "A database operation failed.".to_string(),
                    None,
                )
            }
            AppError::Validation(validation_errors) => {
                let field_errors: Vec<FieldError> = validation_errors
                    .field_errors()
                    .iter()
                    .flat_map(|(field, errs)| {
                        let field_name = field.to_string();
                        errs.iter().map(move |e| FieldError {
                            field: field_name.clone(),
                            message: e.message.as_ref().map_or_else(
                                || format!("{field_name} is invalid"),
                                ToString::to_string,
                            ),
                            code: Some(e.code.to_string()),
                        })
                    })
                    .collect();

                (
                    StatusCode::BAD_REQUEST,
                    "VALIDATION_ERROR",
                    "Validation failed".to_string(),
                    Some(field_errors),
                )
            }
            AppError::NotFound(msg) => (StatusCode::NOT_FOUND, "NOT_FOUND", msg.clone(), None),
            AppError::Unauthorized(msg) => {
                (StatusCode::UNAUTHORIZED, "UNAUTHORIZED", msg.clone(), None)
            }
            AppError::Forbidden(msg) => (StatusCode::FORBIDDEN, "FORBIDDEN", msg.clone(), None),
            AppError::BadRequest(msg) => {
                (StatusCode::BAD_REQUEST, "BAD_REQUEST", msg.clone(), None)
            }
            AppError::Conflict(msg) => (StatusCode::CONFLICT, "CONFLICT", msg.clone(), None),
            AppError::TooManyRequests(msg) => (
                StatusCode::TOO_MANY_REQUESTS,
                "TOO_MANY_REQUESTS",
                msg.clone(),
                None,
            ),
            AppError::Internal(err) => {
                tracing::error!("Internal server error: {:?}", err);
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "INTERNAL_ERROR",
                    "An unexpected error occurred.".to_string(),
                    None,
                )
            }
        };

        let body = Json(ErrorResponse {
            status: false,
            error: ErrorDetail {
                code: code.to_string(),
                message,
                errors,
            },
        });

        (status, body).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_row_not_found_to_404() {
        let resp = AppError::Database(sqlx::Error::RowNotFound).into_response();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn maps_bad_request_and_conflict_statuses() {
        assert_eq!(
            AppError::BadRequest("bad".into()).into_response().status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            AppError::Conflict("dup".into()).into_response().status(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            AppError::Unauthorized("unauth".into())
                .into_response()
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }
}
