use crate::jaeger::types::UITrace;
use std::collections::HashSet;
use std::net::Ipv4Addr;

/// Применяет все adjusters последовательно к трейсу.
pub fn adjust(trace: &mut UITrace) {
    dedup_span_ids(trace);
    adjust_ip_tags(trace);
    sort_log_fields(trace);
    normalize_span_references(trace);
}

/// Удаляет spans с дублирующимися span_id (оставляет первый).
pub fn dedup_span_ids(trace: &mut UITrace) {
    let mut seen: HashSet<String> = HashSet::new();
    trace.spans.retain(|s| seen.insert(s.span_id.clone()));
}

/// Конвертирует ip-теги из числового представления в строку "a.b.c.d".
pub fn adjust_ip_tags(trace: &mut UITrace) {
    for span in &mut trace.spans {
        for tag in &mut span.tags {
            if tag.key == "ip" {
                if let Some(n) = tag.value.as_u64() {
                    let ip = Ipv4Addr::from(n as u32);
                    tag.value = serde_json::Value::String(ip.to_string());
                    tag.value_type = "string".to_string();
                }
            }
        }
    }
}

/// Сортирует log entries по timestamp внутри каждого span.
pub fn sort_log_fields(trace: &mut UITrace) {
    for span in &mut trace.spans {
        span.logs.sort_by_key(|l| l.timestamp);
    }
}

/// Нормализует ссылки: убирает self-references и дубликаты.
pub fn normalize_span_references(trace: &mut UITrace) {
    let trace_id = trace.trace_id.clone();
    for span in &mut trace.spans {
        let span_id = span.span_id.clone();
        let mut seen: HashSet<String> = HashSet::new();
        span.references.retain(|r| {
            if r.trace_id == trace_id && r.span_id == span_id {
                return false;
            }
            seen.insert(format!("{}:{}", r.trace_id, r.span_id))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jaeger::types::*;
    use std::collections::HashMap;

    fn make_trace() -> UITrace {
        let mut processes = HashMap::new();
        processes.insert(
            "p1".to_string(),
            UIProcess {
                service_name: "svc".to_string(),
                tags: vec![],
            },
        );
        UITrace {
            trace_id: "abc".to_string(),
            spans: vec![
                UISpan {
                    trace_id: "abc".to_string(),
                    span_id: "s1".to_string(),
                    flags: 0,
                    operation_name: "op".to_string(),
                    references: vec![],
                    start_time: 1000,
                    duration: 100,
                    tags: vec![],
                    logs: vec![
                        UILog {
                            timestamp: 200,
                            fields: vec![],
                        },
                        UILog {
                            timestamp: 100,
                            fields: vec![],
                        },
                    ],
                    process_id: "p1".to_string(),
                    warnings: vec![],
                },
                // дубликат
                UISpan {
                    trace_id: "abc".to_string(),
                    span_id: "s1".to_string(),
                    flags: 0,
                    operation_name: "op".to_string(),
                    references: vec![],
                    start_time: 1000,
                    duration: 100,
                    tags: vec![],
                    logs: vec![],
                    process_id: "p1".to_string(),
                    warnings: vec![],
                },
            ],
            processes,
            warnings: vec![],
        }
    }

    #[test]
    fn test_dedup_spans() {
        let mut trace = make_trace();
        dedup_span_ids(&mut trace);
        assert_eq!(trace.spans.len(), 1);
    }

    #[test]
    fn test_sort_log_fields() {
        let mut trace = make_trace();
        sort_log_fields(&mut trace);
        let logs = &trace.spans[0].logs;
        assert!(logs[0].timestamp <= logs[1].timestamp);
    }

    #[test]
    fn test_adjust_ip_tags() {
        let mut trace = make_trace();
        trace.spans[0].tags.push(UITag {
            key: "ip".to_string(),
            value_type: "int64".to_string(),
            value: serde_json::json!(3232235521u64), // 192.168.0.1
        });
        adjust_ip_tags(&mut trace);
        let ip_tag = trace.spans[0].tags.iter().find(|t| t.key == "ip").unwrap();
        assert_eq!(ip_tag.value, serde_json::Value::String("192.168.0.1".to_string()));
    }

    #[test]
    fn test_normalize_removes_self_reference() {
        let mut trace = make_trace();
        trace.spans[0].references.push(crate::jaeger::types::UIReference {
            ref_type: "CHILD_OF".to_string(),
            trace_id: "abc".to_string(),
            span_id: "s1".to_string(), // self-reference
        });
        normalize_span_references(&mut trace);
        assert!(trace.spans[0].references.is_empty());
    }
}
