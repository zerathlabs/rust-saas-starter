use axum::{
    Json,
    extract::{FromRequest, Request, rejection::JsonRejection},
};
use serde::de::DeserializeOwned;
use validator::Validate;

use crate::error::AppError;

/// Axum extractor that deserializes JSON and runs `validator::Validate`,
/// returning structured `AppError` rejections for malformed payloads or field errors.
#[derive(Debug, Clone, Copy, Default)]
pub struct ValidatedJson<T>(pub T);

impl<S, T> FromRequest<S> for ValidatedJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Validate,
    Json<T>: FromRequest<S, Rejection = JsonRejection>,
{
    type Rejection = AppError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let Json(value) = Json::<T>::from_request(req, state)
            .await
            .map_err(|e| match e {
                JsonRejection::JsonDataError(err) => {
                    AppError::BadRequest(format!("Invalid JSON: {}", err.body_text()))
                }
                JsonRejection::JsonSyntaxError(err) => {
                    AppError::BadRequest(format!("JSON syntax error: {}", err.body_text()))
                }
                JsonRejection::MissingJsonContentType(_) => {
                    AppError::BadRequest("Missing Content-Type: application/json header".into())
                }
                JsonRejection::BytesRejection(_) => {
                    AppError::BadRequest("Failed to read request body".into())
                }
                _ => AppError::BadRequest("Invalid request body".into()),
            })?;

        value.validate()?;

        Ok(Self(value))
    }
}
