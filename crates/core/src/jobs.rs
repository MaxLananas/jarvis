//! Resumable jobs, idempotency keys and admission backpressure.
//!
//! A tunnel disconnects mid-request: the agent must be able to ask for the job again with its id and
//! receive only what it has not seen (`cursor`), never re-run the act. Reusing `wire::JobView` keeps
//! the shape already known to clients.

use crate::wire::JobView;

/// Request fingerprint bound to an idempotency key (method, path, session, body).
pub fn fingerprint(method: &str, path: &str, session: &str, body: &[u8]) -> [u8; 32] {
    blake3::hash(&[method.as_bytes(), b"|", path.as_bytes(), b"|", session.as_bytes(), b"|", body].concat()).into()
}
use std::collections::BTreeMap;

pub const MAX_IN_FLIGHT: usize = 64;
pub const MAX_JOBS: usize = 256;
pub const DEFAULT_IDEMPOTENCY_TTL_MS: u64 = 120_000;

/// Gate before doing any expensive work. Returns `false` when saturated so the caller answers 429
/// instead of accepting work it cannot finish.
#[derive(Default)]
pub struct InFlight {
    active: usize,
}

impl InFlight {
    pub fn enter(&mut self) -> bool {
        if self.active >= MAX_IN_FLIGHT {
            return false;
        }
        self.active += 1;
        true
    }

    pub fn leave(&mut self) {
        self.active = self.active.saturating_sub(1);
    }

    pub fn active(&self) -> usize {
        self.active
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobState {
    pub job_id: String,
    pub cursor: u64,
    pub done: bool,
    pub chunks: BTreeMap<u64, String>,
    pub updated_ms: u64,
    pub correlation: String,
}

impl JobState {
    pub fn view(&self, poll_after_ms: u64) -> JobView {
        JobView {
            job_id: self.job_id.clone(),
            cursor: self.cursor,
            poll_after_ms,
            truncated_before: None,
            done: self.done,
        }
    }
}

/// Append-only per-job chunks, readable from any cursor after a reconnect.
#[derive(Default)]
pub struct JobLedger {
    jobs: BTreeMap<String, JobState>,
}

impl JobLedger {
    pub fn start(&mut self, id: &str, now_ms: u64, correlation: &str) -> bool {
        if self.jobs.len() >= MAX_JOBS || self.jobs.contains_key(id) {
            return false;
        }
        self.jobs.insert(
            id.to_string(),
            JobState { job_id: id.to_string(), cursor: 0, done: false, chunks: BTreeMap::new(), updated_ms: now_ms, correlation: correlation.to_string() },
        );
        true
    }

    pub fn append(&mut self, id: &str, chunk: &str, done: bool, now_ms: u64) -> Option<JobView> {
        let job = self.jobs.get_mut(id)?;
        if job.done {
            return Some(job.view(0));
        }
        job.chunks.insert(job.cursor, chunk.to_string());
        job.cursor += 1;
        job.done = done;
        job.updated_ms = now_ms;
        Some(job.view(0))
    }

    /// Resume after a disconnect: only chunks after `after_cursor`.
    pub fn resume(&self, id: &str, after_cursor: u64) -> Option<(JobView, Vec<(u64, String)>)> {
        let job = self.jobs.get(id)?;
        let chunks = job.chunks.range(after_cursor..)
            .map(|(k, v)| (*k, v.clone()))
            .collect();
        Some((job.view(0), chunks))
    }

    pub fn drop_expired(&mut self, now_ms: u64, ttl_ms: u64) {
        self.jobs.retain(|_, j| !j.done || now_ms.saturating_sub(j.updated_ms) <= ttl_ms);
    }

    pub fn len(&self) -> usize {
        self.jobs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.jobs.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Idempotency {
    Fresh,
    Replay(Vec<u8>),
    Conflict,
}

/// `x-px-idempotency` deduplicates a signed act. The fingerprint binds the key to method, path,
/// session and body hash so reusing one key for a different act is refused rather than answered
/// with the previous result.
#[derive(Default)]
pub struct IdempotencyCache {
    entries: BTreeMap<String, (u64, [u8; 32], Vec<u8>)>,
    ttl_ms: u64,
}

impl IdempotencyCache {
    pub fn new(ttl_ms: u64) -> Self {
        IdempotencyCache { entries: BTreeMap::new(), ttl_ms }
    }

    pub fn check(&mut self, key: &str, fingerprint: [u8; 32], now_ms: u64) -> Idempotency {
        self.entries.retain(|_, (at, _, _)| now_ms.saturating_sub(*at) <= self.ttl_ms);
        match self.entries.get(key) {
            None => Idempotency::Fresh,
            Some((_, saved, response)) if *saved == fingerprint => Idempotency::Replay(response.clone()),
            Some(_) => Idempotency::Conflict,
        }
    }

    pub fn remember(&mut self, key: &str, fingerprint: [u8; 32], response: Vec<u8>, now_ms: u64) {
        if self.entries.len() >= MAX_JOBS {
            self.entries.retain(|_, (at, _, _)| now_ms.saturating_sub(*at) <= self.ttl_ms);
        }
        self.entries.insert(key.to_string(), (now_ms, fingerprint, response));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backpressure_admits_up_to_the_bound() {
        let mut gate = InFlight::default();
        for _ in 0..MAX_IN_FLIGHT { assert!(gate.enter()); }
        assert!(!gate.enter());
        gate.leave();
        assert!(gate.enter());
    }

    #[test]
    fn a_job_resumes_from_its_cursor_after_a_disconnect() {
        let mut ledger = JobLedger::default();
        assert!(ledger.start("j1", 1_000, "req_1"));
        assert!(!ledger.start("j1", 1_001, "req_2"));
        ledger.append("j1", "first", false, 1_010);
        ledger.append("j1", "second", false, 1_020);
        let (view, chunks) = ledger.resume("j1", 1).unwrap();
        assert_eq!(view.cursor, 2);
        assert_eq!(chunks, vec![(1, "second".to_string())]);
        assert!(ledger.append("j1", "third", true, 1_030).is_some());
        assert_eq!(ledger.resume("j1", 2).unwrap().1, vec![(2, "third".to_string())]);
    }

    #[test]
    fn idempotency_replays_only_the_exact_same_act() {
        let mut cache = IdempotencyCache::new(10_000);
        let fp = [7u8; 32];
        assert_eq!(cache.check("k1", fp, 1_000), Idempotency::Fresh);
        cache.remember("k1", fp, b"answer".to_vec(), 1_000);
        assert_eq!(cache.check("k1", fp, 2_000), Idempotency::Replay(b"answer".to_vec()));
        assert_eq!(cache.check("k1", [8u8; 32], 2_000), Idempotency::Conflict);
        assert_eq!(cache.check("k1", fp, 20_000), Idempotency::Fresh);
    }
}
