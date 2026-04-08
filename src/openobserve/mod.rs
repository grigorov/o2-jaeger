pub mod types;
pub use types::*;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use reqwest::Client;

use crate::{config::OpenObserveConfig, error::AppError};

pub struct OpenObserveService {
    client: Client,
    pub config: OpenObserveConfig,
}

impl OpenObserveService {
    pub fn new(config: OpenObserveConfig) -> Self {
        Self {
            client: Client::new(),
            config,
        }
    }

    pub fn trace_stream_name(&self) -> &str {
        if !self.config.trace_stream.is_empty() {
            &self.config.trace_stream
        } else {
            "default"
        }
    }

    pub fn trace_list_index_stream_name(&self) -> &str {
        if !self.config.trace_list_index_stream.is_empty() {
            &self.config.trace_list_index_stream
        } else {
            "trace_list_index"
        }
    }

    pub fn distinct_values_stream_name(&self) -> String {
        if !self.config.distinct_values_stream.is_empty() {
            self.config.distinct_values_stream.clone()
        } else {
            format!("distinct_values_traces_{}", self.trace_stream_name())
        }
    }

    pub fn sql_to_base64(&self, sql: &str) -> String {
        BASE64.encode(sql.as_bytes())
    }

    async fn do_search(
        &self,
        query: &OOSearchQuery,
        api_template: &str,
    ) -> Result<OpenObserveResp, AppError> {
        let org = if self.config.org.is_empty() {
            "default"
        } else {
            &self.config.org
        };
        let url = format!(
            "{}{}",
            self.config.addr.trim_end_matches('/'),
            api_template.replace("{}", org)
        );
        let search_type = query
            .search_type
            .clone()
            .unwrap_or_else(|| UI_SEARCH_TYPE.to_string());

        let resp = self
            .client
            .post(&url)
            .header("Content-Type", "application/json")
            .header("Authorization", format!("Basic {}", self.config.auth))
            .query(&[("search_type", &search_type)])
            .json(query)
            .send()
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(AppError::OpenObserve {
                code: status.as_u16(),
                message: body,
            });
        }

        let oo_resp: OpenObserveResp = resp
            .json()
            .await
            .map_err(|e| AppError::Internal(format!("Parse error: {e}")))?;

        if let Some(detail) = &oo_resp.took_detail {
            if detail.total > 4000 {
                tracing::warn!(
                    took_ms = detail.total,
                    session_id = ?oo_resp.trace_id,
                    "Slow OpenObserve query"
                );
            }
        }

        Ok(oo_resp)
    }

    pub async fn search_traces(&self, query: OOSearchQuery) -> Result<OpenObserveResp, AppError> {
        self.do_search(&query, SEARCH_TRACE_API).await
    }

    pub async fn search_metadata(
        &self,
        query: OOSearchQuery,
    ) -> Result<OpenObserveResp, AppError> {
        self.do_search(&query, SEARCH_METADATA_API).await
    }

    pub async fn get_service(&self) -> Result<OpenObserveResp, AppError> {
        let sql = format!(
            "SELECT service_name FROM {} GROUP BY service_name",
            self.distinct_values_stream_name()
        );
        let query = self.build_window_query(&sql, self.config.default_servicename_size, 168);

        match self.search_metadata(query).await {
            Ok(r) => Ok(r),
            Err(e) if e.is_stream_not_found() => {
                let sql = format!(
                    "SELECT service_name FROM {} GROUP BY service_name",
                    self.trace_stream_name()
                );
                let q = self.build_window_query(&sql, self.config.default_servicename_size, 168);
                self.search_traces(q).await
            }
            Err(e) => Err(e),
        }
    }

    pub async fn get_service_operation(
        &self,
        service_name: &str,
        search_type: Option<String>,
    ) -> Result<OpenObserveResp, AppError> {
        let safe_svc = service_name.replace('\'', "''");
        let sql = format!(
            "SELECT operation_name FROM {} WHERE service_name = '{}' GROUP BY operation_name",
            self.distinct_values_stream_name(),
            safe_svc
        );
        let mut query =
            self.build_window_query(&sql, self.config.default_operationname_size, 168);
        query.search_type = search_type.clone();

        match self.search_metadata(query).await {
            Ok(r) => Ok(r),
            Err(e) if e.is_stream_not_found() => {
                let sql = format!(
                    "SELECT operation_name FROM {} WHERE service_name = '{}' GROUP BY operation_name",
                    self.trace_stream_name(),
                    safe_svc
                );
                let mut q =
                    self.build_window_query(&sql, self.config.default_operationname_size, 168);
                q.search_type = search_type;
                self.search_traces(q).await
            }
            Err(e) => Err(e),
        }
    }

    /// Строит запрос к metadata API с окном `hours_back` часов назад до сейчас.
    fn build_window_query(&self, sql: &str, size: i64, hours_back: i64) -> OOSearchQuery {
        let now = chrono::Utc::now();
        let start = (now - chrono::TimeDelta::hours(hours_back)).timestamp_micros();
        let end = now.timestamp_micros();
        OOSearchQuery::new_metadata(self.sql_to_base64(sql), size, start, end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_config() -> OpenObserveConfig {
        OpenObserveConfig {
            addr: "http://localhost".to_string(),
            auth: "dGVzdA==".to_string(),
            org: "default".to_string(),
            trace_stream: "".to_string(),
            trace_list_index_stream: "".to_string(),
            distinct_values_stream: "".to_string(),
            default_trace_detail_search_range_time: 24,
            default_queryui_max_search_range_time: 1,
            default_servicename_size: 1000,
            default_operationname_size: 10000,
            default_span_size: 10000,
        }
    }

    #[test]
    fn test_stream_names_defaults() {
        let svc = OpenObserveService::new(make_config());
        assert_eq!(svc.trace_stream_name(), "default");
        assert_eq!(svc.trace_list_index_stream_name(), "trace_list_index");
        assert_eq!(
            svc.distinct_values_stream_name(),
            "distinct_values_traces_default"
        );
    }

    #[test]
    fn test_sql_base64_encoding() {
        let svc = OpenObserveService::new(make_config());
        let encoded = svc.sql_to_base64("SELECT 1");
        assert_eq!(encoded, BASE64.encode("SELECT 1"));
    }
}
