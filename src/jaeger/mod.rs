pub mod adjusters;
pub mod to_domain;
pub mod types;

pub use types::*;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use std::collections::HashMap;

use crate::{
    config::Config,
    error::AppError,
    openobserve::{
        OOSearchQuery, OOSearchQueryInner, OpenObserveService, BACKGROUND_SEARCH_TYPE,
        UI_SEARCH_TYPE,
    },
};
use to_domain::build_ui_trace;

pub struct JaegerService {
    pub oo: OpenObserveService,
    pub config: crate::config::OpenObserveConfig,
}

impl JaegerService {
    pub fn new(cfg: Config) -> Self {
        let oo = OpenObserveService::new(cfg.openobserve.clone());
        Self {
            config: cfg.openobserve,
            oo,
        }
    }

    pub async fn get_services(&self) -> JaegerResponse {
        match self.oo.get_service().await {
            Ok(resp) => {
                let data: Vec<serde_json::Value> = resp
                    .hits
                    .iter()
                    .filter_map(|h| h.get("service_name"))
                    .cloned()
                    .collect();
                let total = data.len();
                JaegerResponse {
                    data: serde_json::json!(data),
                    total,
                    limit: 0,
                    offset: 0,
                    errors: vec![],
                }
            }
            Err(e) => JaegerResponse::with_error(e.status_code(), e.to_string()),
        }
    }

    pub async fn get_operations(
        &self,
        service_name: &str,
        search_type: Option<String>,
    ) -> JaegerResponse {
        match self.oo.get_service_operation(service_name, search_type).await {
            Ok(resp) => {
                let data: Vec<serde_json::Value> = resp
                    .hits
                    .iter()
                    .filter_map(|h| h.get("operation_name"))
                    .cloned()
                    .collect();
                let total = data.len();
                JaegerResponse {
                    data: serde_json::json!(data),
                    total,
                    limit: 0,
                    offset: 0,
                    errors: vec![],
                }
            }
            Err(e) => JaegerResponse::with_error(e.status_code(), e.to_string()),
        }
    }

    pub async fn get_trace(
        &self,
        trace_id: &str,
        start_us: Option<i64>,
        end_us: Option<i64>,
    ) -> JaegerResponse {
        let now_us = chrono::Utc::now().timestamp_micros();
        let start = start_us.unwrap_or_else(|| {
            now_us - self.config.default_trace_detail_search_range_time * 3600 * 1_000_000
        });
        let end = end_us.unwrap_or(now_us);

        let sql = format!(
            "SELECT * FROM {} WHERE trace_id = '{}' ORDER BY start_time",
            self.oo.trace_stream_name(),
            trace_id.replace('\'', "''")
        );

        let query = OOSearchQuery {
            aggs: serde_json::Value::Object(serde_json::Map::new()),
            encoding: "base64".to_string(),
            search_type: None,
            query: OOSearchQueryInner {
                sql_mode: "full".to_string(),
                start_time: start,
                end_time: end,
                from: 0,
                size: -1,
                sql: BASE64.encode(sql.as_bytes()),
                skip_wal: false,
            },
        };

        match self.oo.search_traces(query).await {
            Err(e) => JaegerResponse::with_error(e.status_code(), e.to_string()),
            Ok(resp) if resp.hits.is_empty() => JaegerResponse::empty(),
            Ok(resp) => {
                let mut trace = build_ui_trace(trace_id, &resp.hits);
                adjusters::adjust(&mut trace);
                JaegerResponse {
                    data: serde_json::json!([trace]),
                    total: 1,
                    limit: 0,
                    offset: 0,
                    errors: vec![],
                }
            }
        }
    }

    pub async fn find_traces(&self, q: &TraceQueryParameters) -> JaegerResponse {
        // Шаг 1: получить trace_ids
        let trace_ids = match self.find_trace_ids(q).await {
            Ok(ids) if ids.is_empty() => return JaegerResponse::empty(),
            Ok(ids) => ids,
            Err(e) => return JaegerResponse::with_error(e.status_code(), e.to_string()),
        };

        // Шаг 2: получить spans по trace_ids
        let now_us = chrono::Utc::now().timestamp_micros();
        let start = q
            .start_time_min
            .map(|t| t.timestamp_micros())
            .unwrap_or_else(|| now_us - 3600 * 1_000_000);
        let end = q
            .start_time_max
            .map(|t| t.timestamp_micros())
            .unwrap_or(now_us);

        let ids_sql = trace_ids
            .iter()
            .map(|id| id.replace('\'', "''"))
            .collect::<Vec<_>>()
            .join("','");
        let sql = format!(
            "SELECT * FROM {} WHERE trace_id IN('{}') ORDER BY start_time DESC",
            self.oo.trace_stream_name(),
            ids_sql
        );

        let search_type = self.version_to_search_type(&q.version);
        let query = OOSearchQuery {
            aggs: serde_json::Value::Object(serde_json::Map::new()),
            encoding: "base64".to_string(),
            search_type: Some(search_type.to_string()),
            query: OOSearchQueryInner {
                sql_mode: "full".to_string(),
                start_time: start,
                end_time: end,
                from: 0,
                size: self.config.default_span_size,
                sql: BASE64.encode(sql.as_bytes()),
                skip_wal: q.version == "v3",
            },
        };

        match self.oo.search_traces(query).await {
            Err(e) => JaegerResponse::with_error(e.status_code(), e.to_string()),
            Ok(resp) if resp.hits.is_empty() => JaegerResponse::empty(),
            Ok(resp) => {
                // Группируем spans по trace_id
                let mut by_trace: HashMap<
                    String,
                    Vec<HashMap<String, serde_json::Value>>,
                > = HashMap::new();
                for hit in resp.hits {
                    let tid = hit
                        .get("trace_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    if !tid.is_empty() {
                        by_trace.entry(tid).or_default().push(hit);
                    }
                }

                let traces: Vec<UITrace> = by_trace
                    .iter()
                    .map(|(tid, hits)| {
                        let mut t = build_ui_trace(tid, hits);
                        adjusters::adjust(&mut t);
                        t
                    })
                    .collect();

                let total = traces.len();
                JaegerResponse {
                    data: serde_json::json!(traces),
                    total,
                    limit: 0,
                    offset: 0,
                    errors: vec![],
                }
            }
        }
    }

    async fn find_trace_ids(
        &self,
        q: &TraceQueryParameters,
    ) -> Result<Vec<String>, AppError> {
        let (sql, use_trace_api) = self.build_trace_ids_sql(q);
        let now_us = chrono::Utc::now().timestamp_micros();
        let start = q
            .start_time_min
            .map(|t| t.timestamp_micros())
            .unwrap_or_else(|| now_us - 3600 * 1_000_000);
        let end = q
            .start_time_max
            .map(|t| t.timestamp_micros())
            .unwrap_or(now_us);

        let search_type = self.version_to_search_type(&q.version);
        let mut query = OOSearchQuery {
            aggs: serde_json::Value::Object(serde_json::Map::new()),
            encoding: "base64".to_string(),
            search_type: Some(search_type.to_string()),
            query: OOSearchQueryInner {
                sql_mode: "full".to_string(),
                start_time: start,
                end_time: end,
                from: 0,
                size: q.num_traces as i64,
                sql: BASE64.encode(sql.as_bytes()),
                skip_wal: q.version == "v3",
            },
        };

        let resp = if use_trace_api {
            self.oo.search_traces(query).await
        } else {
            match self.oo.search_metadata(query.clone()).await {
                Err(e) if e.is_stream_not_found() => {
                    // fallback: перестроить SQL для trace stream
                    let fallback_sql = self
                        .build_trace_ids_sql_for_stream(q, self.oo.trace_stream_name());
                    query.query.sql = BASE64.encode(fallback_sql.as_bytes());
                    self.oo.search_traces(query).await
                }
                other => other,
            }
        }?;

        if resp.hits.is_empty() {
            return Ok(vec![]);
        }

        Ok(resp
            .hits
            .iter()
            .filter_map(|h| h.get("trace_id")?.as_str().map(str::to_string))
            .collect())
    }

    /// Строит SQL для получения trace_ids.
    /// Возвращает (sql, use_trace_api).
    fn build_trace_ids_sql(&self, q: &TraceQueryParameters) -> (String, bool) {
        let has_filters = !q.tags.is_empty()
            || !q.operation_names.is_empty()
            || q.duration_min.is_some()
            || q.duration_max.is_some();

        if has_filters {
            let stream = self.oo.trace_stream_name();
            (self.build_trace_ids_sql_for_stream(q, stream), true)
        } else {
            let stream = self.oo.trace_list_index_stream_name();
            let cond = self.build_sql_conditions(q);
            let mut sql = format!(
                "SELECT trace_id, MIN(_timestamp) AS _timestamp FROM {}",
                stream
            );
            if !cond.is_empty() {
                sql += &format!(" WHERE {}", cond.join(" AND "));
            }
            sql += " GROUP BY trace_id ORDER BY _timestamp DESC";
            if q.num_traces > 0 {
                sql += &format!(" LIMIT {}", q.num_traces);
            }
            (sql, false)
        }
    }

    fn build_trace_ids_sql_for_stream(&self, q: &TraceQueryParameters, stream: &str) -> String {
        let cond = self.build_sql_conditions(q);
        let mut sql = format!(
            "SELECT trace_id, MIN(start_time) AS _timestamp FROM {}",
            stream
        );
        if !cond.is_empty() {
            sql += &format!(" WHERE {}", cond.join(" AND "));
        }
        sql += " GROUP BY trace_id ORDER BY _timestamp DESC";
        if q.num_traces > 0 {
            sql += &format!(" LIMIT {}", q.num_traces);
        }
        sql
    }

    fn build_sql_conditions(&self, q: &TraceQueryParameters) -> Vec<String> {
        let mut cond = Vec::new();

        match q.service_names.len() {
            1 => cond.push(format!(
                "service_name='{}'",
                q.service_names[0].replace('\'', "''")
            )),
            n if n > 1 => {
                let joined = q
                    .service_names
                    .iter()
                    .map(|s| s.replace('\'', "''"))
                    .collect::<Vec<_>>()
                    .join("','");
                cond.push(format!("service_name IN('{}')", joined));
            }
            _ => {}
        }

        if !q.operation_names.is_empty() {
            let joined = q
                .operation_names
                .iter()
                .map(|s| s.replace('\'', "''"))
                .collect::<Vec<_>>()
                .join("','");
            cond.push(format!("operation_name IN('{}')", joined));
        }

        if let Some(min) = q.duration_min {
            cond.push(format!("duration >= {}", min.as_micros()));
        }
        if let Some(max) = q.duration_max {
            cond.push(format!("duration <= {}", max.as_micros()));
        }

        if !q.tags.is_empty() {
            let tag_conds: Vec<String> = q
                .tags
                .iter()
                .map(|(k, v)| {
                    if k == "error" && v == "true" {
                        "span_status='ERROR'".to_string()
                    } else {
                        format!(
                            "{}='{}'",
                            k.replace('\'', "''"),
                            v.replace('\'', "''")
                        )
                    }
                })
                .collect();
            if !tag_conds.is_empty() {
                cond.push(format!("({})", tag_conds.join(" AND ")));
            }
        }

        cond
    }

    fn version_to_search_type<'a>(&self, version: &'a str) -> &'a str {
        match version {
            "v3" | "v4" | "report" => BACKGROUND_SEARCH_TYPE,
            _ => UI_SEARCH_TYPE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::OpenObserveConfig;

    fn make_service() -> JaegerService {
        let cfg = Config {
            openobserve: OpenObserveConfig {
                addr: "http://localhost".to_string(),
                auth: "dGVzdA==".to_string(),
                org: "default".to_string(),
                trace_stream: "default".to_string(),
                trace_list_index_stream: "trace_list_index".to_string(),
                distinct_values_stream: "distinct_values_traces_default".to_string(),
                default_trace_detail_search_range_time: 24,
                default_queryui_max_search_range_time: 1,
                default_servicename_size: 1000,
                default_operationname_size: 10000,
                default_span_size: 10000,
            },
        };
        JaegerService::new(cfg)
    }

    #[test]
    fn test_build_sql_no_filters() {
        let svc = make_service();
        let q = TraceQueryParameters {
            service_names: vec!["my-svc".to_string()],
            num_traces: 20,
            ..Default::default()
        };
        let (sql, use_trace) = svc.build_trace_ids_sql(&q);
        assert!(!use_trace); // без фильтров → metadata API
        assert!(sql.contains("trace_list_index"));
        assert!(sql.contains("service_name='my-svc'"));
        assert!(sql.contains("LIMIT 20"));
    }

    #[test]
    fn test_build_sql_with_operation_filter() {
        let svc = make_service();
        let q = TraceQueryParameters {
            service_names: vec!["my-svc".to_string()],
            operation_names: vec!["GET /foo".to_string()],
            num_traces: 10,
            ..Default::default()
        };
        let (sql, use_trace) = svc.build_trace_ids_sql(&q);
        assert!(use_trace); // с operation → trace API
        assert!(sql.contains("default"));
        assert!(sql.contains("operation_name IN('GET /foo')"));
    }

    #[test]
    fn test_version_search_type() {
        let svc = make_service();
        assert_eq!(svc.version_to_search_type("v3"), BACKGROUND_SEARCH_TYPE);
        assert_eq!(svc.version_to_search_type("v4"), BACKGROUND_SEARCH_TYPE);
        assert_eq!(svc.version_to_search_type("report"), BACKGROUND_SEARCH_TYPE);
        assert_eq!(svc.version_to_search_type(""), UI_SEARCH_TYPE);
    }

    #[test]
    fn test_error_tag_maps_to_span_status() {
        let svc = make_service();
        let q = TraceQueryParameters {
            service_names: vec!["svc".to_string()],
            tags: [("error".to_string(), "true".to_string())]
                .into_iter()
                .collect(),
            ..Default::default()
        };
        let cond = svc.build_sql_conditions(&q);
        assert!(cond.iter().any(|c| c.contains("span_status='ERROR'")));
    }
}
