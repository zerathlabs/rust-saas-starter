use tokio::signal;
use tokio_util::sync::CancellationToken;

/// Spawns OS signal listeners (`Ctrl+C` and `SIGTERM`) that cancel the returned token.
pub fn shutdown_token() -> CancellationToken {
    let token = CancellationToken::new();
    let cloned = token.clone();

    tokio::spawn(async move {
        let ctrl_c = async {
            if let Err(err) = signal::ctrl_c().await {
                tracing::error!(error = %err, "Failed to install Ctrl+C handler");
            }
        };

        #[cfg(unix)]
        let terminate = async {
            match signal::unix::signal(signal::unix::SignalKind::terminate()) {
                Ok(mut sig) => {
                    sig.recv().await;
                }
                Err(err) => {
                    tracing::error!(error = %err, "Failed to install SIGTERM handler");
                    std::future::pending::<()>().await;
                }
            }
        };

        #[cfg(not(unix))]
        let terminate = std::future::pending::<()>();

        tokio::select! {
            () = ctrl_c => {
                tracing::warn!("Received Ctrl+C, starting graceful shutdown");
            }
            () = terminate => {
                tracing::warn!("Received SIGTERM, starting graceful shutdown");
            }
        }

        cloned.cancel();
    });

    token
}
