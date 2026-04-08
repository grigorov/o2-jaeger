use std::collections::HashMap;

use crate::jaeger::types::{UILog, UIProcess, UIReference, UISpan, UITag, UITrace};

const FIXED_KEYS: &[&str] = &[
    "service_name",
    "start_time",
    "end_time",
    "_timestamp",
    "trace_id",
    "span_id",
    "duration",
    "flags",
    "operation_name",
];

fn cast_i64(v: &serde_json::Value) -> i64 {
    match v {
        serde_json::Value::Number(n) => n.as_i64().unwrap_or(0),
        serde_json::Value::String(s) => s.parse().unwrap_or(0),
        _ => 0,
    }
}

fn cast_u32(v: &serde_json::Value) -> u32 {
    cast_i64(v) as u32
}

fn cast_str(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => String::new(),
        other => other.to_string().trim_matches('"').to_string(),
    }
}

fn span_kind_str(kind: i64) -> &'static str {
    match kind {
        1 => "internal",
        2 => "server",
        3 => "client",
        4 => "producer",
        5 => "consumer",
        _ => "unspecified",
    }
}

/// Конвертирует OO hit в (UISpan, UIProcess).
/// process_id — строка вида "p1", "p2", ...
pub fn convert_oo_hit_to_span(
    hit: &HashMap<String, serde_json::Value>,
    process_id: &str,
) -> (UISpan, UIProcess) {
    let null = serde_json::Value::Null;

    let trace_id = cast_str(hit.get("trace_id").unwrap_or(&null));
    let span_id = cast_str(hit.get("span_id").unwrap_or(&null));
    let service_name = cast_str(hit.get("service_name").unwrap_or(&null));
    let operation_name = cast_str(hit.get("operation_name").unwrap_or(&null));
    let flags = cast_u32(hit.get("flags").unwrap_or(&null));
    let duration = cast_i64(hit.get("duration").unwrap_or(&null));

    // start_time в OO — наносекунды; конвертируем в микросекунды
    let start_ns = cast_i64(hit.get("start_time").unwrap_or(&null));
    let start_time_us = start_ns / 1_000;

    // Удаляем фиксированные ключи
    let remaining: HashMap<&str, &serde_json::Value> = hit
        .iter()
        .filter(|(k, _)| !FIXED_KEYS.contains(&k.as_str()))
        .map(|(k, v)| (k.as_str(), v))
        .collect();

    let mut span_tags: Vec<UITag> = Vec::new();
    let mut process_tags: Vec<UITag> = Vec::new();
    let mut logs: Vec<UILog> = Vec::new();
    let mut references: Vec<UIReference> = Vec::new();

    // Reference из parent span/trace полей
    let parent_span_id = cast_str(
        remaining
            .get("reference_parent_span_id")
            .unwrap_or(&&serde_json::Value::Null),
    );
    if !parent_span_id.is_empty() {
        let parent_trace_id = cast_str(
            remaining
                .get("reference_parent_trace_id")
                .unwrap_or(&&serde_json::Value::Null),
        );
        let raw_ref_type = cast_str(
            remaining
                .get("reference_ref_type")
                .unwrap_or(&&serde_json::Value::Null),
        )
        .to_uppercase();
        let ref_type = if raw_ref_type == "FOLLOWS_FROM" {
            "FOLLOWS_FROM"
        } else {
            "CHILD_OF"
        };
        references.push(UIReference {
            ref_type: ref_type.to_string(),
            trace_id: parent_trace_id,
            span_id: parent_span_id,
        });
    }

    // Events → logs
    if let Some(events_val) = remaining.get("events") {
        let events_str = cast_str(events_val);
        if !events_str.is_empty() {
            if let Ok(evs) = serde_json::from_str::<Vec<serde_json::Value>>(&events_str) {
                for ev in evs {
                    if let serde_json::Value::Object(map) = ev {
                        let ts_ns = map
                            .get("_timestamp")
                            .map(cast_i64)
                            .unwrap_or(0);
                        let ts_us = ts_ns / 1_000;
                        let fields: Vec<UITag> = map
                            .iter()
                            .filter(|(k, _)| *k != "_timestamp")
                            .map(|(k, v)| UITag::string(k.clone(), cast_str(v)))
                            .collect();
                        logs.push(UILog {
                            timestamp: ts_us,
                            fields,
                        });
                    }
                }
            }
        }
    }

    // Поля которые обрабатываются отдельно (не идут в process_tags)
    const SPECIAL_KEYS: &[&str] = &[
        "reference_parent_span_id",
        "reference_parent_trace_id",
        "reference_ref_type",
        "events",
        "span_kind",
        "span_status",
    ];

    // span_kind → span.kind tag
    if let Some(v) = remaining.get("span_kind") {
        let kind_str = span_kind_str(cast_i64(v));
        span_tags.push(UITag::string("span.kind", kind_str));
    }

    // span_status → otel.status_code tag + error bool if ERROR
    if let Some(v) = remaining.get("span_status") {
        let status = cast_str(v);
        span_tags.push(UITag::string("otel.status_code", status.clone()));
        if status == "ERROR" {
            span_tags.push(UITag::bool("error", true));
        }
    }

    // Все остальные поля → process tags
    // (репликация поведения Go: пустой regex совпадает со всем)
    for (k, v) in &remaining {
        if !SPECIAL_KEYS.contains(k) {
            process_tags.push(UITag::string(k.to_string(), cast_str(v)));
        }
    }

    let span = UISpan {
        trace_id,
        span_id,
        flags,
        operation_name,
        references,
        start_time: start_time_us,
        duration,
        tags: span_tags,
        logs,
        process_id: process_id.to_string(),
        warnings: vec![],
    };

    let process = UIProcess {
        service_name,
        tags: process_tags,
    };

    (span, process)
}

/// Строит UITrace из списка OO hits для одного trace_id.
pub fn build_ui_trace(
    trace_id: &str,
    hits: &[HashMap<String, serde_json::Value>],
) -> UITrace {
    use std::collections::BTreeMap;

    // Сопоставляем service_name → process_id
    let mut service_to_pid: BTreeMap<String, String> = BTreeMap::new();
    let mut pid_counter = 1usize;

    for hit in hits {
        let svc = cast_str(hit.get("service_name").unwrap_or(&serde_json::Value::Null));
        if !svc.is_empty() && !service_to_pid.contains_key(&svc) {
            service_to_pid.insert(svc, format!("p{pid_counter}"));
            pid_counter += 1;
        }
    }

    let mut spans: Vec<UISpan> = Vec::new();
    let mut processes: HashMap<String, UIProcess> = HashMap::new();

    for hit in hits {
        let svc = cast_str(hit.get("service_name").unwrap_or(&serde_json::Value::Null));
        let pid = service_to_pid.get(&svc).cloned().unwrap_or_else(|| {
            let p = format!("p{pid_counter}");
            pid_counter += 1;
            p
        });

        let (span, process) = convert_oo_hit_to_span(hit, &pid);
        processes.entry(pid).or_insert(process);
        spans.push(span);
    }

    UITrace {
        trace_id: trace_id.to_string(),
        spans,
        processes,
        warnings: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn make_hit() -> HashMap<String, serde_json::Value> {
        let mut m = HashMap::new();
        m.insert("trace_id".to_string(), json!("abc123"));
        m.insert("span_id".to_string(), json!("def456"));
        m.insert("service_name".to_string(), json!("my-service"));
        m.insert("operation_name".to_string(), json!("HTTP GET"));
        // start_time in nanoseconds: 1_000_000_000_000_000 ns = 1_000_000_000_000 us
        m.insert("start_time".to_string(), json!(1_000_000_000_000_000i64));
        m.insert("duration".to_string(), json!(1000i64));
        m.insert("flags".to_string(), json!(1i64));
        m.insert("span_status".to_string(), json!("OK"));
        m.insert("span_kind".to_string(), json!(2i64)); // server
        m
    }

    #[test]
    fn test_convert_basic_span() {
        let hit = make_hit();
        let (span, process) = convert_oo_hit_to_span(&hit, "p1");
        assert_eq!(span.trace_id, "abc123");
        assert_eq!(span.span_id, "def456");
        assert_eq!(span.operation_name, "HTTP GET");
        assert_eq!(span.duration, 1000);
        assert_eq!(span.process_id, "p1");
        assert_eq!(process.service_name, "my-service");
        // start_time: 1_000_000_000_000_000 ns / 1000 = 1_000_000_000_000 us
        assert_eq!(span.start_time, 1_000_000_000_000i64);
    }

    #[test]
    fn test_span_kind_tag() {
        let hit = make_hit();
        let (span, _) = convert_oo_hit_to_span(&hit, "p1");
        let kind_tag = span.tags.iter().find(|t| t.key == "span.kind");
        assert!(kind_tag.is_some());
        assert_eq!(
            kind_tag.unwrap().value,
            serde_json::Value::String("server".to_string())
        );
    }

    #[test]
    fn test_span_status_error() {
        let mut hit = make_hit();
        hit.insert("span_status".to_string(), json!("ERROR"));
        let (span, _) = convert_oo_hit_to_span(&hit, "p1");
        let status_tag = span.tags.iter().find(|t| t.key == "otel.status_code");
        assert!(status_tag.is_some());
        let error_tag = span.tags.iter().find(|t| t.key == "error");
        assert!(error_tag.is_some());
        assert_eq!(error_tag.unwrap().value, serde_json::Value::Bool(true));
    }

    #[test]
    fn test_reference_child_of() {
        let mut hit = make_hit();
        hit.insert(
            "reference_parent_span_id".to_string(),
            json!("parent1"),
        );
        hit.insert(
            "reference_parent_trace_id".to_string(),
            json!("abc123"),
        );
        hit.insert("reference_ref_type".to_string(), json!("CHILD_OF"));
        let (span, _) = convert_oo_hit_to_span(&hit, "p1");
        assert_eq!(span.references.len(), 1);
        assert_eq!(span.references[0].ref_type, "CHILD_OF");
        assert_eq!(span.references[0].span_id, "parent1");
    }

    #[test]
    fn test_custom_field_becomes_process_tag() {
        let mut hit = make_hit();
        hit.insert("http.url".to_string(), json!("https://example.com"));
        let (_, process) = convert_oo_hit_to_span(&hit, "p1");
        let url_tag = process.tags.iter().find(|t| t.key == "http.url");
        assert!(url_tag.is_some());
    }

    #[test]
    fn test_build_ui_trace() {
        let mut hit = make_hit();
        hit.insert(
            "reference_parent_span_id".to_string(),
            json!("parent1"),
        );
        hit.insert(
            "reference_parent_trace_id".to_string(),
            json!("abc123"),
        );
        hit.insert("reference_ref_type".to_string(), json!("CHILD_OF"));
        let trace = build_ui_trace("abc123", &[hit]);
        assert_eq!(trace.trace_id, "abc123");
        assert_eq!(trace.spans.len(), 1);
        assert!(trace.processes.contains_key("p1"));
    }
}
