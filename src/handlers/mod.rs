pub mod query_parser;
pub mod services;
pub mod traces;

use axum::{
    routing::get,
    Router,
};

use crate::AppState;

pub fn create_router(state: AppState) -> Router {
    Router::new()
        .route("/api/services", get(services::get_services))
        .route("/api/services/{service_name}/operations", get(services::get_operations))
        .route("/api/traces", get(traces::search_traces))
        .route("/api/traces/{trace_id}", get(traces::get_trace))
        .with_state(state)
}
