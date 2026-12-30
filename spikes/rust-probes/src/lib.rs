//! Std-only helpers used by the R2 probe binaries.
//! No network code lives here; `bin/probe.rs` performs the real HTTP calls via curl.

use std::collections::{BTreeMap, HashSet};

/// Coarse access classification of an HTTP status, for the probe journal.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Verdict {
    /// 2xx: resource answered without credentials.
    Reachable,
    /// 429: rate-limited, reachable but throttled. Documented, not hidden.
    RateLimited,
    /// 401/403: refused. Documented as a wall.
    Refused,
    /// 404 and other 4xx: resource absent for this path.
    Absent,
    /// 0 or 5xx: transport or server failure.
    Failed,
}

pub fn classify(status: u16) -> Verdict {
    match status {
        200..=299 => Verdict::Reachable,
        429 => Verdict::RateLimited,
        401 | 403 => Verdict::Refused,
        400..=499 => Verdict::Absent,
        _ => Verdict::Failed,
    }
}

/// Returns (kept, dropped_duplicates) preserving first occurrence order.
pub fn dedup_lines<'a, I: IntoIterator<Item = &'a str>>(lines: I) -> (Vec<&'a str>, usize) {
    let mut seen = HashSet::new();
    let mut kept = Vec::new();
    let mut dropped = 0usize;
    for l in lines {
        let t = l.trim();
        if t.is_empty() {
            continue;
        }
        if seen.insert(t) {
            kept.push(t);
        } else {
            dropped += 1;
        }
    }
    (kept, dropped)
}

/// Counts occurrences per key, sorted by key (deterministic output).
pub fn count_by<'a, I: IntoIterator<Item = &'a str>>(keys: I) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for k in keys {
        *m.entry(k.to_string()).or_insert(0) += 1;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_maps_documented_statuses() {
        assert_eq!(classify(200), Verdict::Reachable);
        assert_eq!(classify(429), Verdict::RateLimited);
        assert_eq!(classify(403), Verdict::Refused);
        assert_eq!(classify(404), Verdict::Absent);
        assert_eq!(classify(503), Verdict::Failed);
        assert_eq!(classify(0), Verdict::Failed);
    }

    #[test]
    fn dedup_keeps_first_and_counts_drops() {
        let (kept, dropped) = dedup_lines(["a", " b ", "a", "", "c", "b"]);
        assert_eq!(kept, vec!["a", "b", "c"]);
        assert_eq!(dropped, 2);
    }

    #[test]
    fn count_by_is_sorted() {
        let m = count_by(["x", "a", "x"]);
        let keys: Vec<_> = m.keys().cloned().collect();
        assert_eq!(keys, vec!["a".to_string(), "x".to_string()]);
        assert_eq!(m["x"], 2);
    }
}
