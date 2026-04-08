use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;

/// Верхнеуровневый JSON ответ, совместимый с Jaeger UI
#[derive(Debug, Serialize, Deserialize)]
pub struct JaegerResponse {
    pub data: serde_json::Value,
    pub total: usize,
    pub limit: usize,
    pub offset: usize,
    pub errors: Vec<JaegerError>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct JaegerError {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<u16>,
    pub msg: String,
    #[serde(rename = "traceID", skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<String>,
}

impl JaegerResponse {
    pub fn empty() -> Self {
        Self {
            data: serde_json::json!([]),
            total: 0,
            limit: 0,
            offset: 0,
            errors: vec![],
        }
    }

    pub fn with_error(code: u16, msg: String) -> Self {
        Self {
            data: serde_json::json!([]),
            total: 0,
            limit: 0,
            offset: 0,
            errors: vec![JaegerError {
                code: Some(code),
                msg,
                trace_id: None,
            }],
        }
    }
}

/// Трейс в формате Jaeger UI JSON
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct UITrace {
    pub trace_id: String,
    pub spans: Vec<UISpan>,
    pub processes: HashMap<String, UIProcess>,
    pub warnings: Vec<String>,
}

/// Span в формате Jaeger UI JSON
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct UISpan {
    pub trace_id: String,
    pub span_id: String,
    pub flags: u32,
    pub operation_name: String,
    pub references: Vec<UIReference>,
    /// Unix microseconds
    pub start_time: i64,
    /// Microseconds
    pub duration: i64,
    pub tags: Vec<UITag>,
    pub logs: Vec<UILog>,
    pub process_id: String,
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct UIProcess {
    pub service_name: String,
    pub tags: Vec<UITag>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct UITag {
    pub key: String,
    #[serde(rename = "type")]
    pub value_type: String,
    pub value: serde_json::Value,
}

impl UITag {
    pub fn string(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value_type: "string".to_string(),
            value: serde_json::Value::String(value.into()),
        }
    }
    pub fn bool(key: impl Into<String>, value: bool) -> Self {
        Self {
            key: key.into(),
            value_type: "bool".to_string(),
            value: serde_json::Value::Bool(value),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct UILog {
    pub timestamp: i64,
    pub fields: Vec<UITag>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct UIReference {
    pub ref_type: String,
    pub trace_id: String,
    pub span_id: String,
}

/// Параметры запроса трейсов (от Jaeger UI)
#[derive(Debug, Clone, Default)]
pub struct TraceQueryParameters {
    pub service_names: Vec<String>,
    pub operation_names: Vec<String>,
    pub tags: HashMap<String, String>,
    pub start_time_min: Option<chrono::DateTime<chrono::Utc>>,
    pub start_time_max: Option<chrono::DateTime<chrono::Utc>>,
    pub duration_min: Option<Duration>,
    pub duration_max: Option<Duration>,
    pub num_traces: usize,
    pub version: String,
}
