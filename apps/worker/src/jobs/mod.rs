use std::future::Future;

use db::PgPool;
use email::EmailSender;

pub mod auth_cleanup;
pub mod email_queue;

async fn run_isolated_job<T, E, F>(job_name: &'static str, fut: F) -> Option<T>
where
    E: std::fmt::Display,
    F: Future<Output = Result<T, E>>,
{
    match fut.await {
        Ok(value) => Some(value),
        Err(err) => {
            tracing::error!(job = job_name, error = %err, "Worker job failed; continuing");
            None
        }
    }
}

pub async fn run_job_poll(pool: &PgPool, sender: &impl EmailSender) -> anyhow::Result<()> {
    let mut failures = 0_u8;

    let reclaimed = run_isolated_job(
        "reclaim_stale_email_jobs",
        telemetry::with_db_span(
            "background_job",
            "reclaim_stale",
            email_queue::service::reclaim_stale_jobs(pool),
        ),
    )
    .await
    .unwrap_or_else(|| {
        failures += 1;
        0
    });

    let processed = run_isolated_job(
        "process_email_queue",
        email_queue::service::process_pending_email_jobs(pool, sender),
    )
    .await
    .unwrap_or_else(|| {
        failures += 1;
        0
    });

    if reclaimed > 0 || processed > 0 || failures > 0 {
        tracing::info!(
            reclaimed_jobs = reclaimed,
            emails_processed = processed,
            failures,
            "Email queue poll completed"
        );
    }

    if failures > 0 {
        anyhow::bail!("{failures} job poll step(s) failed");
    }

    Ok(())
}

pub async fn run_maintenance_sweep(pool: &PgPool) -> anyhow::Result<()> {
    let mut failures = 0_u8;

    let (sessions_pruned, verifications_pruned, jobs_pruned) = run_isolated_job(
        "auth_and_job_cleanup",
        telemetry::with_db_span(
            "auth_tokens",
            "prune_expired",
            auth_cleanup::cleanup_expired_records(pool),
        ),
    )
    .await
    .unwrap_or_else(|| {
        failures += 1;
        (0, 0, 0)
    });

    tracing::info!(
        sessions_pruned,
        verifications_pruned,
        jobs_pruned,
        failures,
        "Maintenance sweep completed"
    );

    if failures > 0 {
        anyhow::bail!("{failures} maintenance job(s) failed");
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn isolated_job_failure_does_not_skip_subsequent_jobs() {
        let mut ran_second = false;

        let first: Option<u64> = run_isolated_job("failing_job", async {
            Err::<u64, _>(anyhow::anyhow!("boom"))
        })
        .await;
        let second: Option<u64> = run_isolated_job("healthy_job", async {
            ran_second = true;
            Ok::<u64, anyhow::Error>(3)
        })
        .await;

        assert!(first.is_none());
        assert!(ran_second);
        assert_eq!(second, Some(3));
    }
}
