use awaaz::{
    config::Config,
    db,
    scheduler::{self, SchedulerSettings},
    state::AppState,
    whatsapp,
};
use axum::{routing::get, Router};
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

async fn health() -> &'static str {
    "ok"
}

/// Stop cleanly on Ctrl+C (development) and on SIGTERM (what `docker stop` sends).
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut stream) => {
                stream.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("shutdown signal received");
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Load .env in development; in Docker the variables come from the environment.
    dotenvy::dotenv().ok();

    // Production default is info: it never prints what people said in their voice notes.
    // For development set RUST_LOG=info,awaaz=debug to see transcripts.
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,awaaz=info")),
        )
        .init();

    let config = Config::from_env()?;
    let pool = db::connect(&config.database_url).await?;
    db::run_migrations(&pool).await?;
    tracing::info!("database ready, migrations applied");

    let bind_addr = config.bind_addr.clone();
    let state = AppState::new(config, pool);

    // Daily summaries and housekeeping run in the background.
    scheduler::spawn(state.clone(), SchedulerSettings::from_env());

    let app = Router::new()
        .route("/health", get(health))
        .merge(whatsapp::webhook::router())
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&bind_addr).await?;
    tracing::info!("awaaz listening on {bind_addr}");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}