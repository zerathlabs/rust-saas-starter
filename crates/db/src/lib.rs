use std::time::Duration;

use common::Config;
use sqlx::postgres::PgPoolOptions;

pub mod jobs;

pub use sqlx::PgPool;

/// Creates a PostgreSQL connection pool tuned for cloud/serverless or containerized Postgres.
pub async fn connect(config: &Config) -> Result<PgPool, sqlx::Error> {
    tracing::info!(
        max_connections = config.database_max_connections,
        min_connections = config.database_min_connections,
        "Connecting to PostgreSQL database..."
    );

    let pool = PgPoolOptions::new()
        .max_connections(config.database_max_connections)
        .min_connections(config.database_min_connections)
        .acquire_timeout(Duration::from_secs(config.database_acquire_timeout_secs))
        .idle_timeout(Duration::from_secs(config.database_idle_timeout_secs))
        .max_lifetime(Duration::from_secs(config.database_max_lifetime_secs))
        // Ping before checkout to recover cleanly from serverless scale-to-zero or dropped idle sockets.
        .test_before_acquire(true)
        .connect(&config.database_url)
        .await?;

    tracing::info!("Database connection pool established.");
    Ok(pool)
}

/// Applies pending SQLx migrations from `migrations/`.
pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    tracing::info!("Running database migrations...");
    sqlx::migrate!("../../migrations").run(pool).await?;
    tracing::info!("Migrations applied successfully.");
    Ok(())
}

/// Pings the database to verify pool connectivity for readiness checks.
pub async fn health_check(pool: &PgPool) -> bool {
    sqlx::query("SELECT 1").execute(pool).await.is_ok()
}

/// Drains and closes all active database connections during graceful shutdown.
pub async fn close(pool: &PgPool) {
    tracing::info!("Closing database connection pool...");
    pool.close().await;
}
