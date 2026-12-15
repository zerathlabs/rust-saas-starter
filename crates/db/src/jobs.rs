use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

pub const JOB_TYPE_SEND_EMAIL: &str = "send_email";

/// Strongly-typed outbox payload shared by `server` (producer) and `worker` (consumer).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "template", rename_all = "snake_case")]
pub enum EmailJobPayload {
    VerifyEmail {
        to: String,
        recipient_name: String,
        verification_url: String,
        expires_minutes: u32,
    },
    ResetPassword {
        to: String,
        recipient_name: String,
        reset_url: String,
        expires_minutes: u32,
    },
}

/// Enqueues a background job inside the caller's database transaction or connection.
pub async fn enqueue_email_job(
    conn: &mut PgConnection,
    payload: &EmailJobPayload,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::new_v4();
    let json = serde_json::to_value(payload).map_err(|err| sqlx::Error::Encode(Box::new(err)))?;

    sqlx::query(
        r#"
        INSERT INTO background_job (id, job_type, payload, status, run_at)
        VALUES ($1, $2, $3, 'pending', now())
        "#,
    )
    .bind(id)
    .bind(JOB_TYPE_SEND_EMAIL)
    .bind(json)
    .execute(conn)
    .await?;

    Ok(id)
}
