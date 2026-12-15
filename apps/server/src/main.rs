use std::{env, net::SocketAddr, sync::Arc};

use common::Config;
use server::{create_router, openapi::ApiDoc, state::AppState};
use utoipa::OpenApi;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let subcommand = env::args().nth(1);
    if subcommand.as_deref() == Some("openapi") {
        let json = ApiDoc::openapi().to_pretty_json()?;
        println!("{json}");
        return Ok(());
    }

    let cfg = Config::load()?;
    telemetry::init_tracing(&cfg);
    let config = Arc::new(cfg);

    match subcommand.as_deref() {
        Some("migrate") => {
            let pool = db::connect(&config).await?;
            db::migrate(&pool).await?;
            db::close(&pool).await;
            return Ok(());
        }
        Some(other) => {
            return Err(
                format!("Unknown subcommand '{other}'. Supported: `migrate`, `openapi`").into(),
            );
        }
        None => {}
    }

    let pool = db::connect(&config).await?;
    if config.run_migrations {
        db::migrate(&pool).await?;
    } else {
        tracing::info!("RUN_MIGRATIONS=false; skipping startup migrations.");
    }

    let shutdown_pool = pool.clone();
    let state = AppState {
        pool,
        config: Arc::clone(&config),
    };

    let app = create_router(state);
    let shutdown = common::shutdown_token();
    let listener = tokio::net::TcpListener::bind((config.host.as_str(), config.port)).await?;
    let bound_addr = listener.local_addr()?;
    tracing::info!("Server listening on http://{bound_addr}");
    tracing::info!(
        "API docs available at http://localhost:{}/docs",
        bound_addr.port()
    );

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        shutdown.cancelled().await;
    })
    .await?;

    db::close(&shutdown_pool).await;
    tracing::info!("Server shutdown complete.");
    Ok(())
}
