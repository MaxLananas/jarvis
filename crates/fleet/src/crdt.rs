//! LWW-Element-Set CRDT for task pointers. Merge is associative, commutative and idempotent, so
//! replicas that exchanged deltas in different orders converge. Only content hashes travel here:
//! no task body, key or token is ever placed in a CRDT value.

use crate::identity::{NodeId, NodeIdentity};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointerOp {
    pub op_id: String,
    pub key: String,
    /// blake3 hash of the referenced task/pointer; never the secret itself.
    pub value_hash: String,
    pub tombstone: bool,
    pub ts_ms: u64,
    pub node: String,
    pub sig: String,
}

impl PointerOp {
    fn payload(&self) -> Vec<u8> {
        serde_json::to_vec(&(self.op_id.as_str(), self.key.as_str(), self.value_hash.as_str(), self.tombstone, self.ts_ms)).unwrap_or_default()
    }

    pub fn set(node: &NodeIdentity, key: &str, value: &[u8], ts_ms: u64) -> Result<Self, String> {
        Self::make(node, key, blake3::hash(value).to_hex().to_string(), false, ts_ms)
    }

    pub fn remove(node: &NodeIdentity, key: &str, ts_ms: u64) -> Result<Self, String> {
        Self::make(node, key, blake3::hash(b"").to_hex().to_string(), true, ts_ms)
    }

    fn make(node: &NodeIdentity, key: &str, value_hash: String, tombstone: bool, ts_ms: u64) -> Result<Self, String> {
        if key.is_empty() || key.len() > 128 { return Err("bad key".into()); }
        let id = node.node_id();
        let mut op = PointerOp {
            op_id: blake3::hash(format!("{}|{}|{}|{}", id.as_str(), key, value_hash, ts_ms).as_bytes()).to_hex().to_string(),
            key: key.to_string(),
            value_hash,
            tombstone,
            ts_ms,
            node: id.as_str().to_string(),
            sig: String::new(),
        };
        op.sig = node.sign_frame("crdt.pointer", &op.payload(), ts_ms)?;
        Ok(op)
    }
}

/// The node id is a blake3 hash, not the public key, so public keys travel alongside signed CRDT ops
/// in the envelope; `Replica` holds that key map and verifies before merging.
#[derive(Default)]
pub struct Replica {
    keys: BTreeMap<NodeId, [u8; 32]>,
    winners: BTreeMap<String, PointerOp>,
}

impl Replica {
    pub fn trust(&mut self, node: &NodeIdentity) {
        if let Some(public) = node.public_bytes() {
            self.keys.insert(node.node_id(), public);
        }
    }

    pub fn merge(&mut self, op: PointerOp) -> bool {
        let id = NodeId(op.node.clone());
        let Some(public) = self.keys.get(&id) else { return false };
        if id != NodeId::from_public(public) { return false; }
        if !NodeIdentity::verify_frame(public, "crdt.pointer", &op.payload(), op.ts_ms, &id, &op.sig) {
            return false;
        }
        let rank = |o: &PointerOp| (o.ts_ms, o.node.clone(), o.op_id.clone());
        let replace = match self.winners.get(&op.key) {
            None => true,
            Some(current) => rank(&op) > rank(current),
        };
        if replace { self.winners.insert(op.key.clone(), op); }
        true
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.winners.get(key).filter(|op| !op.tombstone).map(|op| op.value_hash.as_str())
    }

    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.winners.keys()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replicas_converge_regardless_of_delta_order_and_never_store_plaintext() {
        let a = NodeIdentity::from_seed(&[21u8; 32]);
        let b = NodeIdentity::from_seed(&[22u8; 32]);
        let mut r1 = Replica::default();
        let mut r2 = Replica::default();
        for node in [&a, &b] { r1.trust(node); r2.trust(node); }
        let op1 = PointerOp::set(&a, "task-1", b"top-secret-payload", 1_000).unwrap();
        let op2 = PointerOp::set(&b, "task-1", b"other-payload", 2_000).unwrap();
        let op3 = PointerOp::remove(&a, "task-1", 3_000).unwrap();

        for op in [&op1, &op2, &op3] { assert!(r1.merge(op.clone())); }
        for op in [&op3, &op1, &op2] { assert!(r2.merge(op.clone())); }
        assert_eq!(r1.get("task-1"), None, "tombstone did not win");
        assert_eq!(r1.winners, r2.winners);
        assert!(!serde_json::to_string(&r1.winners).unwrap().contains("top-secret-payload"));

        // A tampered op is refused.
        let mut forged = op2.clone();
        forged.value_hash = blake3::hash(b"forged").to_hex().to_string();
        assert!(!r1.merge(forged));
    }
}
