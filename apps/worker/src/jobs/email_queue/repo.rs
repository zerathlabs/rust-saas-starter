use db::{PgPool, jobs::JOB_TYPE_SEND_EMAIL};
use serde_json::Value;
use sqlx::FromRow;
use uuid::Uuid;

#[derive(FromRow)]
pub struct ClaimedJobRow {
    pub id: Uuid,
    pub payload: Value,
    pub attempts: i32,
    pub max_attempts: i32,
}

pub struct EmailQueueRepo;

impl EmailQueueRepo {
    /// Recovers stale `processing` locks left behind by a crashed worker after 5 minutes.
    pub async fn reclaim_stale_jobs(pool: &PgPool) -> Result<u64, sqlx::Error> {
        let res = sqlx::query(
            r#"
            UPDATE background_job
            SET status = CASE WHEN attempts >= max_attempts THEN 'dead' ELSE 'pending' END,
                locked_at = NULL,
                last_error = COALESCE(last_error, 'Reclaimed after stale worker lock'),
                updated_at = now()
            WHERE status = 'processing'
              AND locked_at < now() - INTERVAL '5 minutes'
            "#,
        )
        .execute(pool)
        .await?;

        Ok(res.rows_affected())
    }

    /// Atomically claims the next due pending email job via `FOR UPDATE SKIP LOCKED`.
    pub async fn claim_next_email_job(pool: &PgPool) -> Result<Option<ClaimedJobRow>, sqlx::Error> {
        sqlx::query_as::<_, ClaimedJobRow>(
            r#"
            WITH next_job AS (
                SELECT id
                FROM background_job
                WHERE job_type = $1
                  AND status = 'pending'
                  AND run_at <= now()
                ORDER BY run_at ASC, created_at ASC
                LIMIT 1
                FOR UPDATE SKIP LOCKED
            )
            UPDATE background_job j
            SET status = 'processing',
                attempts = j.attempts + 1,
                locked_at = now(),
                updated_at = now()
            FROM next_job
            WHERE j.id = next_job.id
            RETURNING j.id, j.payload, j.attempts, j.max_attempts
            "#,
        )
        .bind(JOB_TYPE_SEND_EMAIL)
        .fetch_optional(pool)
        .await
    }

    pub async fn mark_completed(pool: &PgPool, job_id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query(
            r#"
            UPDATE background_job
            SET status = 'completed',
                completed_at = now(),
                locked_at = NULL,
                last_error = NULL,
                updated_at = now()
            WHERE id = $1
            "#,
        )
        .bind(job_id)
        .execute(pool)
        .await?;

        Ok(())
    }

    pub async fn mark_failed_or_retry(
        pool: &PgPool,
        job_id: Uuid,
        dead: bool,
        retry_delay_secs: i64,
        error_message: &str,
    ) -> Result<(), sqlx::Error> {
        let next_status = if dead { "dead" } else { "pending" };
        sqlx::query(
            r#"
            UPDATE background_job
            SET status = $2,
                locked_at = NULL,
                run_at = now() + ($3 * INTERVAL '1 second'),
                last_error = $4,
                updated_at = now()
            WHERE id = $1
            "#,
        )
        .bind(job_id)
        .bind(next_status)
        .bind(retry_delay_secs)
        .bind(error_message)
        .execute(pool)
        .await?;

        Ok(())
    }
}
