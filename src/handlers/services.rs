use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde::Deserialize;
use std::collections::HashMap;

use crate::{
    handlers::query_parser::validate_trace_id,
    jaeger::types::JaegerResponse,
    AppState,
};

/// GET /api/services
pub async fn get_services(State(state): State<AppState>) -> Json<JaegerResponse> {
    let response = state.jaeger.get_services().await;
    Json(response)
}

#[derive(Debug, Deserialize)]
pub struct OperationsQuery {
    #[serde(rename = "spanKind")]
    pub span_kind: Option<String>,
}

/// GET /api/services/{service_name}/operations
pub async fn get_operations(
    Path(service_name): Path<String>,
    Query(params): Query<HashMap<String, String>>,
    State(state): State<AppState>,
) -> Json<JaegerResponse> {
    // TraceID validation for service_name (same as Go version)
    if let Err(e) = validate_trace_id(&service_name) {
        return Json(JaegerResponse::with_error(400, e));
    }

    let search_type = params.get("searchType").cloned();
    let response = state.jaeger.get_operations(&service_name, search_type).await;
    Json(response)
}
