use std::{sync::Arc, time::Duration};

use common::Config;
use email::EmailClient;
use tokio::time::MissedTickBehavior;

mod health;
mod jobs;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cfg = Config::load()?;
    telemetry::init_tracing(&cfg);
    let config = Arc::new(cfg);

    let pool = db::connect(&config).await?;
    let email_sender = EmailClient::from_config(&config.email)?;

    tracing::info!(
        job_poll_secs = config.worker_job_poll_secs,
        cleanup_secs = config.worker_cleanup_secs,
        health_port = config.worker_health_port,
        email_provider = email_sender.provider_name(),
        "Background worker started."
    );

    let shutdown = common::shutdown_token();

    let health_handle = tokio::spawn(health::serve_health(
        pool.clone(),
        config.worker_health_port,
        shutdown.clone(),
    ));

    let mut job_ticker = tokio::time::interval(Duration::from_secs(config.worker_job_poll_secs));
    job_ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);

    let mut cleanup_ticker = tokio::time::interval(Duration::from_secs(config.worker_cleanup_secs));
    cleanup_ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            _ = job_ticker.tick() => {
                if let Err(err) = jobs::run_job_poll(&pool, &email_sender).await {
                    tracing::error!(error = %err, "Worker job poll failed");
                }
            }
            _ = cleanup_ticker.tick() => {
                if let Err(err) = jobs::run_maintenance_sweep(&pool).await {
                    tracing::error!(error = %err, "Worker maintenance sweep failed");
                }
            }
            () = shutdown.cancelled() => {
                tracing::warn!("Worker shutting down...");
                break;
            }
        }
    }

    if let Err(err) = health_handle.await {
        tracing::warn!(error = %err, "Worker health probe task exited with join error");
    }

    db::close(&pool).await;
    tracing::info!("Worker shutdown complete.");
    Ok(())
}
