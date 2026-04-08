use figment::{
    providers::{Env, Format, Toml},
    Figment,
};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub openobserve: OpenObserveConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OpenObserveConfig {
    pub addr: String,
    pub auth: String,
    pub org: String,
    pub trace_stream: String,
    pub trace_list_index_stream: String,
    pub distinct_values_stream: String,
    pub default_trace_detail_search_range_time: i64,
    pub default_queryui_max_search_range_time: i64,
    pub default_servicename_size: i64,
    pub default_operationname_size: i64,
    pub default_span_size: i64,
}

/// Загружает конфиг из TOML файла с override из ENV переменных.
/// OO_ADDR → openobserve.addr, OO_ORG → openobserve.org, и т.д.
pub fn load(path: &str) -> Result<Config, figment::Error> {
    Figment::new()
        .merge(Toml::file(path))
        .merge(
            Env::prefixed("OO_")
                .map(|key| format!("openobserve.{}", key.as_str().to_lowercase()).into()),
        )
        .extract()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_load_config_defaults() {
        let cfg = load("config.toml").unwrap();
        assert_eq!(cfg.openobserve.trace_stream, "default");
        assert_eq!(cfg.openobserve.default_span_size, 10000);
    }

    #[test]
    fn test_env_override() {
        std::env::set_var("OO_ORG", "test-org");
        let cfg = load("config.toml").unwrap();
        assert_eq!(cfg.openobserve.org, "test-org");
        std::env::remove_var("OO_ORG");
    }
}
