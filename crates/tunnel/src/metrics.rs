//! Small, dependency-free tunnel counters for observability and auto-repair decisions.

use std::collections::BTreeMap;

#[derive(Default)]
pub struct TunnelMetrics {
    counters: BTreeMap<&'static str, u64>,
}

impl TunnelMetrics {
    pub fn inc(&mut self, key: &'static str) {
        *self.counters.entry(key).or_insert(0) += 1;
    }

    pub fn get(&self, key: &str) -> u64 {
        self.counters.get(key).copied().unwrap_or(0)
    }

    pub fn snapshot(&self) -> BTreeMap<&'static str, u64> {
        self.counters.clone()
    }
}
