use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const SEARCH_TRACE_API: &str = "/api/{}/_search?type=traces";
pub const SEARCH_METADATA_API: &str = "/api/{}/_search?type=metadata";
pub const BACKGROUND_SEARCH_TYPE: &str = "reports";
pub const UI_SEARCH_TYPE: &str = "ui";

#[derive(Debug, Deserialize)]
pub struct OpenObserveResp {
    pub took: Option<i64>,
    pub took_detail: Option<TookDetail>,
    pub hits: Vec<HashMap<String, serde_json::Value>>,
    pub total: i64,
    pub from: Option<i64>,
    pub size: Option<i64>,
    pub scan_size: Option<i64>,
    pub trace_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TookDetail {
    pub total: i64,
    pub idx_took: Option<i64>,
    pub wait_queue: Option<i64>,
    pub cluster_total: Option<i64>,
    pub cluster_wait_queue: Option<i64>,
}

#[derive(Debug, Serialize, Clone)]
pub struct OOSearchQuery {
    pub aggs: serde_json::Value,
    pub query: OOSearchQueryInner,
    pub encoding: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_type: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct OOSearchQueryInner {
    pub sql_mode: String,
    pub start_time: i64,
    pub end_time: i64,
    pub from: i64,
    pub size: i64,
    pub sql: String,
    pub skip_wal: bool,
}

impl OOSearchQuery {
    pub fn new_metadata(sql_b64: String, size: i64, start: i64, end: i64) -> Self {
        Self {
            aggs: serde_json::Value::Object(serde_json::Map::new()),
            encoding: "base64".to_string(),
            search_type: None,
            query: OOSearchQueryInner {
                sql_mode: "full".to_string(),
                start_time: start,
                end_time: end,
                from: 0,
                size,
                sql: sql_b64,
                skip_wal: false,
            },
        }
    }
}
