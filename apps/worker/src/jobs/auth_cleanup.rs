use db::PgPool;

/// Prunes expired auth sessions, expired verification tokens, and completed jobs older than 7 days.
pub async fn cleanup_expired_records(pool: &PgPool) -> Result<(u64, u64, u64), sqlx::Error> {
    let sessions = sqlx::query("DELETE FROM session WHERE expires_at < now()")
        .execute(pool)
        .await?
        .rows_affected();

    let verifications = sqlx::query("DELETE FROM verification WHERE expires_at < now()")
        .execute(pool)
        .await?
        .rows_affected();

    let jobs = sqlx::query(
        "DELETE FROM background_job WHERE status = 'completed' AND completed_at < now() - INTERVAL '7 days'",
    )
    .execute(pool)
    .await?
    .rows_affected();

    Ok((sessions, verifications, jobs))
}
