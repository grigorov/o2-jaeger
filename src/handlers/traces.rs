use axum::{
    extract::{Path, Query, State},
    Json,
};

use crate::{
    handlers::query_parser::{parse_trace_query_map, validate_trace_id},
    jaeger::types::{JaegerResponse, TraceQueryParameters},
    AppState,
};

/// GET /api/traces - поиск трейсов по параметрам
pub async fn search_traces(
    Query(params): Query<std::collections::HashMap<String, String>>,
    State(state): State<AppState>,
) -> Json<JaegerResponse> {
    // Парсим параметры запроса
    let query = match parse_trace_query_map(&params) {
        Ok(q) => q,
        Err(e) => return Json(JaegerResponse::with_error(400, e)),
    };

    // Валидация диапазона поиска (макс 1 час 5 минут как в Go)
    if let Err(e) = validate_query_range(&query, state.jaeger.config.default_queryui_max_search_range_time) {
        return Json(JaegerResponse::with_error(400, e));
    }

    let response = state.jaeger.find_traces(&query).await;
    Json(response)
}

/// GET /api/traces/{trace_id} - получить конкретный трейс
pub async fn get_trace(
    Path(trace_id): Path<String>,
    Query(params): Query<std::collections::HashMap<String, String>>,
    State(state): State<AppState>,
) -> Json<JaegerResponse> {
    // Валидация trace_id (макс 32 hex символа)
    if let Err(e) = validate_trace_id(&trace_id) {
        return Json(JaegerResponse::with_error(400, e));
    }

    // Парсим опциональные start_time / end_time
    let start_us = params
        .get("startTime")
        .and_then(|s| parse_time_param(s).ok());
    let end_us = params
        .get("endTime")
        .and_then(|s| parse_time_param(s).ok());

    let response = state.jaeger.get_trace(&trace_id, start_us, end_us).await;
    Json(response)
}

/// Парсит время из строки (микросекунды или секунды)
fn parse_time_param(s: &str) -> Result<i64, String> {
    let val: i64 = s.parse().map_err(|_| "Invalid time value".to_string())?;
    // Если < 16 цифр - это секунды, конвертируем в микросекунды
    if s.len() < 16 {
        Ok(val * 1_000_000)
    } else {
        Ok(val)
    }
}

/// Валидация диапазона поиска (максимум hours + 5 минут)
fn validate_query_range(
    q: &TraceQueryParameters,
    max_hours: i64,
) -> Result<(), String> {
    let min = q.start_time_min;
    let max = q.start_time_max;

    if let (Some(start), Some(end)) = (min, max) {
        let diff = end - start;
        let max_range = chrono::TimeDelta::hours(max_hours) + chrono::TimeDelta::minutes(5);
        if diff > max_range {
            return Err(format!(
                "Invalid Query: query Time Range is {} > {}h5m0s. Please check your time range",
                format_duration(&diff),
                max_hours
            ));
        }
    }
    Ok(())
}

fn format_duration(d: &chrono::TimeDelta) -> String {
    let secs = d.num_seconds();
    let hours = secs / 3600;
    let mins = (secs % 3600) / 60;
    let secs = secs % 60;
    if hours > 0 {
        format!("{}h{}m{}s", hours, mins, secs)
    } else if mins > 0 {
        format!("{}m{}s", mins, secs)
    } else {
        format!("{}s", secs)
    }
}
