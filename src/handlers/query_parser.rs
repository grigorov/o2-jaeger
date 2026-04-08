use crate::jaeger::types::TraceQueryParameters;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::collections::HashMap;
use std::time::Duration;

#[derive(Debug, Deserialize, Default)]
pub struct TraceQueryRaw {
    pub service: Option<Vec<String>>,
    pub operation: Option<Vec<String>>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub limit: Option<String>,
    #[serde(rename = "minDuration")]
    pub min_duration: Option<String>,
    #[serde(rename = "maxDuration")]
    pub max_duration: Option<String>,
    pub tags: Option<Vec<String>>,
    pub tag: Option<Vec<String>>,
    pub version: Option<String>,
}

pub fn parse_duration_str(s: &str) -> Result<Duration, String> {
    let s = s.trim();
    if let Some(v) = s.strip_suffix("ms") {
        let ms: u64 = v
            .parse()
            .map_err(|e: std::num::ParseIntError| e.to_string())?;
        return Ok(Duration::from_micros(ms * 1_000));
    }
    if let Some(v) = s.strip_suffix("us") {
        let us: u64 = v
            .parse()
            .map_err(|e: std::num::ParseIntError| e.to_string())?;
        return Ok(Duration::from_micros(us));
    }
    if let Some(v) = s.strip_suffix('s') {
        let sec: u64 = v
            .parse()
            .map_err(|e: std::num::ParseIntError| e.to_string())?;
        return Ok(Duration::from_secs(sec));
    }
    if let Some(v) = s.strip_suffix('m') {
        let min: u64 = v
            .parse()
            .map_err(|e: std::num::ParseIntError| e.to_string())?;
        return Ok(Duration::from_secs(min * 60));
    }
    if let Some(v) = s.strip_suffix('h') {
        let h: u64 = v
            .parse()
            .map_err(|e: std::num::ParseIntError| e.to_string())?;
        return Ok(Duration::from_secs(h * 3600));
    }
    Err(format!("unrecognized duration format: {s}"))
}

pub fn parse_time_param(
    value: &str,
    unit: Duration,
) -> Result<Option<DateTime<Utc>>, String> {
    if value.is_empty() {
        return Ok(None);
    }
    let t: i64 = value
        .parse()
        .map_err(|e: std::num::ParseIntError| e.to_string())?;
    if t < 0 {
        return Err("negative time value".to_string());
    }
    let us = (t as u128) * unit.as_micros();
    let dt = DateTime::from_timestamp_micros(us as i64)
        .ok_or_else(|| format!("invalid timestamp: {t}"))?;
    Ok(Some(dt))
}

pub fn parse_tags(
    simple_tags: &[String],
    json_tags: &[String],
) -> Result<HashMap<String, String>, String> {
    let mut result = HashMap::new();
    for tag in simple_tags {
        let parts: Vec<&str> = tag.splitn(2, ':').collect();
        if parts.len() < 2 {
            return Err(format!(
                "malformed tag, expecting key:value, got: {tag}"
            ));
        }
        result.insert(parts[0].to_string(), parts[1].to_string());
    }
    for json_str in json_tags {
        let map: HashMap<String, String> =
            serde_json::from_str(json_str).map_err(|e| format!("malformed tags JSON: {e}"))?;
        result.extend(map);
    }
    Ok(result)
}

const DEFAULT_LIMIT: usize = 20;
// 1h5m в микросекундах
const MAX_SEARCH_RANGE_MICROS: i64 = (60 + 5) * 60 * 1_000_000;

/// Парсит параметры из HashMap (как приходит из Query axum)
pub fn parse_trace_query_map(raw: &HashMap<String, String>) -> Result<TraceQueryParameters, String> {
    let service_names = raw
        .get("service")
        .map(|s| vec![s.clone()])
        .unwrap_or_default();
    let operation_names = raw
        .get("operation")
        .map(|s| vec![s.clone()])
        .unwrap_or_default();

    let start = match raw.get("start") {
        Some(s) if !s.is_empty() => parse_time_param(s, Duration::from_micros(1))?,
        _ => None,
    };
    let end = match raw.get("end") {
        Some(s) if !s.is_empty() => parse_time_param(s, Duration::from_micros(1))?,
        _ => None,
    };

    if let (Some(s), Some(e)) = (start, end) {
        let diff = (e - s).num_microseconds().unwrap_or(0);
        if diff <= 0 {
            return Err("start time must be before end time".to_string());
        }
        if diff > MAX_SEARCH_RANGE_MICROS {
            return Err("time range should not be greater than 1 Hour".to_string());
        }
    }

    let min_duration = match raw.get("minDuration") {
        Some(s) if !s.is_empty() => Some(parse_duration_str(s)?),
        _ => None,
    };
    let max_duration = match raw.get("maxDuration") {
        Some(s) if !s.is_empty() => Some(parse_duration_str(s)?),
        _ => None,
    };
    if let (Some(min), Some(max)) = (min_duration, max_duration) {
        if max < min {
            return Err("maxDuration must be >= minDuration".to_string());
        }
    }

    let num_traces = raw
        .get("limit")
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_LIMIT);

    // tags передаются как JSON строка или отдельные tag параметры
    let tags_json = raw.get("tags").cloned().unwrap_or_default();
    let simple_tags: Vec<String> = raw
        .iter()
        .filter(|(k, _)| k.starts_with("tag:"))
        .map(|(_, v)| v.clone())
        .collect();

    let tags = if !tags_json.is_empty() {
        parse_tags(&[], &[tags_json])?
    } else {
        parse_tags(&simple_tags, &[])?
    };

    let version = raw.get("version").cloned().unwrap_or_default();

    Ok(TraceQueryParameters {
        service_names,
        operation_names,
        tags,
        start_time_min: start,
        start_time_max: end,
        duration_min: min_duration,
        duration_max: max_duration,
        num_traces,
        version,
    })
}

/// Валидация trace_id (максимум 32 hex символа)
pub fn validate_trace_id(id: &str) -> Result<(), String> {
    if id.len() > 32 {
        return Err(format!(
            "traceID length must be less than or equal to 32, got {} characters",
            id.len()
        ));
    }
    // Проверяем что все символы - hex
    if !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("traceID must be hexadecimal string".to_string());
    }
    Ok(())
}

pub fn parse_trace_query(raw: &TraceQueryRaw) -> Result<TraceQueryParameters, String> {
    let service_names = raw.service.clone().unwrap_or_default();
    let operation_names = raw.operation.clone().unwrap_or_default();

    let start = match &raw.start {
        Some(s) if !s.is_empty() => parse_time_param(s, Duration::from_micros(1))?,
        _ => None,
    };
    let end = match &raw.end {
        Some(s) if !s.is_empty() => parse_time_param(s, Duration::from_micros(1))?,
        _ => None,
    };

    if let (Some(s), Some(e)) = (start, end) {
        let diff = (e - s).num_microseconds().unwrap_or(0);
        if diff <= 0 {
            return Err("start time must be before end time".to_string());
        }
        if diff > MAX_SEARCH_RANGE_MICROS {
            return Err("time range should not be greater than 1 Hour".to_string());
        }
    }

    let min_duration = match &raw.min_duration {
        Some(s) if !s.is_empty() => Some(parse_duration_str(s)?),
        _ => None,
    };
    let max_duration = match &raw.max_duration {
        Some(s) if !s.is_empty() => Some(parse_duration_str(s)?),
        _ => None,
    };
    if let (Some(min), Some(max)) = (min_duration, max_duration) {
        if max < min {
            return Err("maxDuration must be >= minDuration".to_string());
        }
    }

    let num_traces = raw
        .limit
        .as_ref()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_LIMIT);

    let simple_tags = raw.tag.clone().unwrap_or_default();
    let json_tags = raw.tags.clone().unwrap_or_default();
    let tags = parse_tags(&simple_tags, &json_tags)?;

    Ok(TraceQueryParameters {
        service_names,
        operation_names,
        tags,
        start_time_min: start,
        start_time_max: end,
        duration_min: min_duration,
        duration_max: max_duration,
        num_traces,
        version: raw.version.clone().unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_duration_ms() {
        assert_eq!(parse_duration_str("1ms").unwrap().as_micros(), 1_000);
    }

    #[test]
    fn test_parse_duration_seconds() {
        assert_eq!(parse_duration_str("2s").unwrap().as_micros(), 2_000_000);
    }

    #[test]
    fn test_parse_tag_colon() {
        let tags =
            parse_tags(&["http.status_code:200".to_string()], &[]).unwrap();
        assert_eq!(tags.get("http.status_code"), Some(&"200".to_string()));
    }

    #[test]
    fn test_parse_tag_json() {
        let tags = parse_tags(&[], &[r#"{"env":"prod"}"#.to_string()]).unwrap();
        assert_eq!(tags.get("env"), Some(&"prod".to_string()));
    }

    #[test]
    fn test_time_from_microseconds() {
        let t = parse_time_param("1000000", Duration::from_micros(1)).unwrap();
        assert!(t.is_some());
    }
}
