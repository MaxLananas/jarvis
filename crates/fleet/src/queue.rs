//! Offline store-and-forward queue with idempotent delivery.
//!
//! Messages are opaque envelopes (opaque = encrypted or already-redacted by the caller): this module
//! never stores keys, tokens or secrets in clear text and refuses payloads that look like a private
//! key or an Authorization header.

use crate::identity::NodeId;
use std::collections::{BTreeMap, VecDeque};

pub const MAX_PER_NODE: usize = 256;
pub const MAX_ENVELOPE_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Envelope {
    pub id: String,
    pub to: NodeId,
    pub kind: String,
    pub payload: Vec<u8>,
}

impl Envelope {
    pub fn validated(self) -> Option<Self> {
        if self.id.is_empty() || self.id.len() > 128 || self.kind.is_empty() || self.payload.len() > MAX_ENVELOPE_BYTES {
            return None;
        }
        let text = String::from_utf8_lossy(&self.payload);
        if text.contains("BEGIN PRIVATE KEY") || text.contains("x-px-sig:") || text.contains("authorization:") {
            return None;
        }
        Some(self)
    }
}

#[derive(Default)]
pub struct OfflineQueue {
    pending: BTreeMap<NodeId, VecDeque<Envelope>>,
    delivered: BTreeMap<String, u64>,
}

impl OfflineQueue {
    pub fn enqueue(&mut self, envelope: Envelope) -> bool {
        let Some(envelope) = envelope.validated() else { return false };
        if self.delivered.contains_key(&envelope.id) { return false; }
        let lane = self.pending.entry(envelope.to.clone()).or_default();
        if lane.iter().any(|e| e.id == envelope.id) || lane.len() >= MAX_PER_NODE {
            return false;
        }
        lane.push_back(envelope);
        true
    }

    /// Drain at most `limit` envelopes for one node, recording their ids for idempotent replay.
    pub fn drain(&mut self, to: &NodeId, limit: usize, now_ms: u64) -> Vec<Envelope> {
        let lane = self.pending.get_mut(to);
        let mut out = Vec::new();
        if let Some(lane) = lane {
            while out.len() < limit {
                let Some(env) = lane.pop_front() else { break };
                self.delivered.insert(env.id.clone(), now_ms);
                out.push(env);
            }
        }
        out
    }

    pub fn pending_for(&self, to: &NodeId) -> usize {
        self.pending.get(to).map(|q| q.len()).unwrap_or(0)
    }

    pub fn prune_delivered(&mut self, now_ms: u64, ttl_ms: u64) {
        self.delivered.retain(|_, at| now_ms.saturating_sub(*at) <= ttl_ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_messages_are_delivered_once_in_order_and_secrets_are_rejected() {
        let node = NodeId("node-a".into());
        let mut q = OfflineQueue::default();
        let mk = |id: &str, payload: &str| Envelope { id: id.into(), to: node.clone(), kind: "task".into(), payload: payload.as_bytes().to_vec() };
        assert!(!q.enqueue(mk("bad", "-----BEGIN PRIVATE KEY-----")));
        assert!(q.enqueue(mk("1", "first")));
        assert!(q.enqueue(mk("2", "second")));
        assert!(!q.enqueue(mk("1", "first")));
        assert_eq!(q.pending_for(&node), 2);
        let first = q.drain(&node, 1, 1_000);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].id, "1");
        assert!(!q.enqueue(mk("1", "first")), "a delivered id was accepted again");
        let rest = q.drain(&node, 10, 1_001);
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].id, "2");
        assert!(q.drain(&node, 10, 1_002).is_empty());
    }
}
