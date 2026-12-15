use db::{PgPool, jobs::EmailJobPayload};
use email::{EmailSender, EmailTemplate};

use super::repo::{ClaimedJobRow, EmailQueueRepo};

const MAX_BATCH_PER_TICK: usize = 50;

pub async fn reclaim_stale_jobs(pool: &PgPool) -> Result<u64, sqlx::Error> {
    EmailQueueRepo::reclaim_stale_jobs(pool).await
}

pub async fn process_pending_email_jobs(
    pool: &PgPool,
    sender: &impl EmailSender,
) -> Result<u64, sqlx::Error> {
    let mut processed = 0_u64;

    for _ in 0..MAX_BATCH_PER_TICK {
        let Some(job) = EmailQueueRepo::claim_next_email_job(pool).await? else {
            break;
        };

        handle_claimed_job(pool, sender, job).await;
        processed += 1;
    }

    Ok(processed)
}

async fn handle_claimed_job(pool: &PgPool, sender: &impl EmailSender, job: ClaimedJobRow) {
    let parsed: Result<EmailJobPayload, _> = serde_json::from_value(job.payload);
    let payload = match parsed {
        Ok(p) => p,
        Err(err) => {
            tracing::error!(job_id = %job.id, error = %err, "Invalid email job payload; marking dead");
            if let Err(db_err) = EmailQueueRepo::mark_failed_or_retry(
                pool,
                job.id,
                true,
                0,
                &format!("Invalid payload: {err}"),
            )
            .await
            {
                tracing::error!(job_id = %job.id, error = %db_err, "Failed to mark corrupt job dead");
            }
            return;
        }
    };

    let (recipient, template) = match payload {
        EmailJobPayload::VerifyEmail {
            to,
            recipient_name,
            verification_url,
            expires_minutes,
        } => (
            to,
            EmailTemplate::VerifyEmail {
                recipient_name,
                verification_url,
                expires_minutes,
            },
        ),
        EmailJobPayload::ResetPassword {
            to,
            recipient_name,
            reset_url,
            expires_minutes,
        } => (
            to,
            EmailTemplate::ResetPassword {
                recipient_name,
                reset_url,
                expires_minutes,
            },
        ),
    };

    let message = template.render(recipient);
    match sender.send(&message).await {
        Ok(()) => {
            if let Err(db_err) = EmailQueueRepo::mark_completed(pool, job.id).await {
                tracing::error!(
                    job_id = %job.id,
                    error = %db_err,
                    "Email delivered but failed to mark background_job completed"
                );
            }
        }
        Err(err) => {
            let is_dead = job.attempts >= job.max_attempts;
            let delay_secs = retry_backoff_secs(job.attempts);
            tracing::warn!(
                job_id = %job.id,
                attempts = job.attempts,
                max_attempts = job.max_attempts,
                dead = is_dead,
                delay_secs,
                error = %err,
                "Email job delivery failed"
            );
            if let Err(db_err) = EmailQueueRepo::mark_failed_or_retry(
                pool,
                job.id,
                is_dead,
                delay_secs,
                &err.to_string(),
            )
            .await
            {
                tracing::error!(
                    job_id = %job.id,
                    error = %db_err,
                    "Failed to record email job retry state"
                );
            }
        }
    }
}

/// Computes bounded exponential backoff (`30s * 2^(attempt-1)`, capped at 1 hour).
pub fn retry_backoff_secs(attempts: i32) -> i64 {
    let shift = u32::try_from(attempts.saturating_sub(1))
        .unwrap_or(0)
        .min(7);
    (30_i64 * (1_i64 << shift)).min(3600)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_bounded_exponential_backoff() {
        assert_eq!(retry_backoff_secs(1), 30);
        assert_eq!(retry_backoff_secs(2), 60);
        assert_eq!(retry_backoff_secs(3), 120);
        assert_eq!(retry_backoff_secs(10), 3600);
    }
}
