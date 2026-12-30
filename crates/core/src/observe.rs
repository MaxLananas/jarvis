//! Correlation and lightweight observability.
//!
//! Every px1 response already carries `x-px-id` as `id`; this module adds a bounded correlation id
//! shared by requests, jobs and audit records, counters, latency percentiles and an OpenTelemetry
//! compatible JSON span line (feature-gated at the consumer). No external SDK dependency.

use std::collections::BTreeMap;

pub const CORRELATION_HEADER: &str = "x-px-correlation-id";
pub const MAX_CORRELATION_LEN: usize = 64;

/// Keep the correlation id printable and bounded so it cannot become a log-injection vector.
pub fn correlation_of(request_id: &str, header: Option<&str>) -> String {
    let raw = header.filter(|s| !s.is_empty()).unwrap_or(request_id);
    let clean: String = raw.chars()
        .take(MAX_CORRELATION_LEN)
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') { c } else { '_' })
        .collect();
    if clean.is_empty() { "-".to_string() } else { clean }
}

#[derive(Default)]
pub struct Metrics {
    counters: BTreeMap<String, u64>,
    latencies_us: Vec<u64>,
}

impl Metrics {
    pub fn count(&mut self, name: &str) {
        *self.counters.entry(name.to_string()).or_insert(0) += 1;
    }

    pub fn latency_us(&mut self, value: u64) {
        self.latencies_us.push(value);
        if self.latencies_us.len() > 10_000 {
            self.latencies_us.drain(..1_000);
        }
    }

    pub fn counter(&self, name: &str) -> u64 {
        self.counters.get(name).copied().unwrap_or(0)
    }

    pub fn p50_us(&self) -> u64 {
        self.percentile(50)
    }

    pub fn p95_us(&self) -> u64 {
        self.percentile(95)
    }

    fn percentile(&self, pct: usize) -> u64 {
        if self.latencies_us.is_empty() { return 0; }
        let mut sorted = self.latencies_us.clone();
        sorted.sort_unstable();
        let index = (sorted.len() * pct / 100).saturating_sub(1).min(sorted.len() - 1);
        sorted[index]
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "counters": self.counters,
            "count": self.latencies_us.len(),
            "p50_us": self.p50_us(),
            "p95_us": self.p95_us(),
        })
    }
}

/// One OTLP-ish JSON span line: trace/span ids derive from the correlation id, never from secrets.
pub fn span_json(correlation: &str, name: &str, started_ms: u64, duration_us: u64, ok: bool) -> String {
    let trace = blake3::hash(format!("trace|{}", correlation).as_bytes()).to_hex().to_string();
    let span = blake3::hash(format!("span|{}|{}|{}", correlation, name, started_ms).as_bytes()).to_hex().to_string();
    serde_json::json!({
        "resource": { "service.name": "proxtrace-px1" },
        "scopeSpans": [{
            "spans": [{
                "traceId": trace,
                "spanId": span,
                "name": name,
                "startTimeUnixNano": started_ms.saturating_mul(1_000_000),
                "durationNano": duration_us.saturating_mul(1_000),
                "attributes": [{ "key": "px1.correlation", "value": { "stringValue": correlation } }],
                "status": { "code": if ok { "STATUS_CODE_OK" } else { "STATUS_CODE_ERROR" } }
            }]
        }]
    }).to_string()
}

/// Optional OTLP-compatible span emission, compiled only with `otel-export`.
#[cfg(feature = "otel-export")]
pub fn emit_span(correlation: &str, name: &str, started_ms: u64, duration_us: u64, ok: bool) -> Option<String> {
    Some(span_json(correlation, name, started_ms, duration_us, ok))
}

#[cfg(not(feature = "otel-export"))]
pub fn emit_span(_correlation: &str, _name: &str, _started_ms: u64, _duration_us: u64, _ok: bool) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correlation_is_sanitised_and_bounded() {
        assert_eq!(correlation_of("req_1", None), "req_1");
        assert_eq!(correlation_of("req_1", Some("a\nb|'c")), "a_b__c");
        assert_eq!(correlation_of("req_1", Some("x".repeat(100).as_str())).len(), MAX_CORRELATION_LEN);
    }

    #[test]
    fn percentiles_and_spans_are_stable() {
        let mut m = Metrics::default();
        for i in 1..=100 { m.latency_us(i * 10); }
        m.count("px1.request");
        assert_eq!(m.counter("px1.request"), 1);
        assert_eq!(m.p50_us(), 500);
        assert_eq!(m.p95_us(), 950);
        let line = span_json("req_1", "px1.request", 1_000, 500, true);
        assert!(line.contains("px1.correlation"));
        assert!(line.contains("STATUS_CODE_OK"));
    }
}
