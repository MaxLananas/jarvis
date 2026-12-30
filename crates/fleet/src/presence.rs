//! Presence, capabilities and heartbeats. A node is only "online" while a signed, recent heartbeat
//! exists; stale entries are evicted so routing never sends work to a dead machine.

use crate::identity::{NodeId, NodeIdentity};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const HEARTBEAT_TTL_MS: u64 = 45_000;
pub const MAX_NODES: usize = 512;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Heartbeat {
    pub node: String,
    pub public: String,
    pub caps: Vec<String>,
    pub load: u32,
    pub at_ms: u64,
    pub sig: String,
}

impl Heartbeat {
    /// Canonical bytes covered by the node's signature (no `sig` field).
    fn payload(&self) -> Vec<u8> {
        serde_json::to_vec(&(self.node.as_str(), self.public.as_str(), &self.caps, self.load, self.at_ms)).unwrap_or_default()
    }

    pub fn sign(node: &NodeIdentity, caps: Vec<String>, load: u32, at_ms: u64) -> Result<Self, String> {
        let id = node.node_id();
        let mut hb = Heartbeat {
            node: id.as_str().to_string(),
            public: node.public.clone(),
            caps,
            load,
            at_ms,
            sig: String::new(),
        };
        hb.sig = node.sign_frame("heartbeat", &hb.payload(), at_ms)?;
        Ok(hb)
    }

    pub fn verify(&self, now_ms: u64, ttl_ms: u64) -> bool {
        if self.at_ms > now_ms + 60_000 || now_ms.saturating_sub(self.at_ms) > ttl_ms { return false; }
        let Some(public) = my_jarvis_core::auth::b64_decode(&self.public) else { return false };
        let Ok(arr): Result<[u8; 32], _> = public.as_slice().try_into() else { return false };
        let id = NodeId::from_public(&arr);
        if id.as_str() != self.node { return false; }
        NodeIdentity::verify_frame(&arr, "heartbeat", &self.payload(), self.at_ms, &id, &self.sig)
    }
}

#[derive(Default)]
pub struct PresenceTable {
    nodes: BTreeMap<NodeId, Heartbeat>,
}

impl PresenceTable {
    pub fn record(&mut self, hb: Heartbeat, now_ms: u64) -> bool {
        if !hb.verify(now_ms, HEARTBEAT_TTL_MS) { return false; }
        let Some(public) = my_jarvis_core::auth::b64_decode(&hb.public) else { return false };
        let Ok(arr): Result<[u8; 32], _> = public.as_slice().try_into() else { return false };
        let id = NodeId::from_public(&arr);
        self.expire(now_ms);
        if !self.nodes.contains_key(&id) && self.nodes.len() >= MAX_NODES {
            return false;
        }
        // Never let an older heartbeat overwrite a newer one.
        if let Some(existing) = self.nodes.get(&id) {
            if existing.at_ms > hb.at_ms { return false; }
        }
        self.nodes.insert(id, hb);
        true
    }

    pub fn expire(&mut self, now_ms: u64) {
        self.nodes.retain(|_, hb| hb.verify(now_ms, HEARTBEAT_TTL_MS));
    }

    pub fn online(&self) -> impl Iterator<Item = (&NodeId, &Heartbeat)> {
        self.nodes.iter()
    }

    pub fn get(&self, id: &NodeId) -> Option<&Heartbeat> {
        self.nodes.get(id)
    }

    pub fn len(&self) -> usize { self.nodes.len() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signed_heartbeat_is_accepted_and_a_forged_one_refused() {
        let node = NodeIdentity::from_seed(&[5u8; 32]);
        let mut table = PresenceTable::default();
        let hb = Heartbeat::sign(&node, vec!["fs.read".into(), "host.exec".into()], 3, 1_000).unwrap();
        assert!(table.record(hb.clone(), 1_000));
        assert_eq!(table.len(), 1);
        assert!(table.get(&node.node_id()).is_some());
        let mut forged = hb.clone();
        forged.load = 0;
        assert!(!table.record(forged, 1_001));
        // Older heartbeats cannot roll back presence.
        let old = Heartbeat::sign(&node, vec![], 99, 900).unwrap();
        assert!(!table.record(old, 1_002));
    }

    #[test]
    fn stale_nodes_are_evicted() {
        let node = NodeIdentity::from_seed(&[6u8; 32]);
        let mut table = PresenceTable::default();
        let hb = Heartbeat::sign(&node, vec!["fs.read".into()], 0, 1_000).unwrap();
        assert!(table.record(hb, 1_000));
        table.expire(1_000 + HEARTBEAT_TTL_MS + 1);
        assert_eq!(table.len(), 0);
    }
}
