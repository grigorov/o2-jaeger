mod config;
mod error;
mod handlers;
mod jaeger;
mod openobserve;

use std::net::SocketAddr;
use std::sync::Arc;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use crate::jaeger::JaegerService;

#[derive(Clone)]
pub struct AppState {
    pub jaeger: Arc<JaegerService>,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "info".into()),
        ))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let cfg = config::load("config.toml").expect("Failed to load config");
    let jaeger_service = JaegerService::new(cfg);
    let state = AppState {
        jaeger: Arc::new(jaeger_service),
    };

    let app = handlers::create_router(state);
    let addr = SocketAddr::from(([0, 0, 0, 0], 8080));
    tracing::info!("Listening on {}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
