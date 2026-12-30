//! Simple leader election by lease — no consensus protocol.
//!
//! A node holds the lease for a bounded TTL and renews it with signed heartbeats. If it stops
//! renewing, another node can claim after expiry. Split-brain is possible under partitions or clock
//! skew larger than the TTL; this is intentional and documented in the threat model.

use crate::identity::{NodeId, NodeIdentity};

pub const DEFAULT_LEASE_MS: u64 = 15_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lease {
    pub holder: NodeId,
    pub term: u64,
    pub expires_ms: u64,
}

#[derive(Default)]
pub struct LeaseTable {
    current: Option<Lease>,
}

impl LeaseTable {
    pub fn claim(&mut self, node: &NodeIdentity, sig: &str, now_ms: u64, ttl_ms: u64) -> Option<Lease> {
        let id = node.node_id();
        let payload = format!("{}|{}", id.as_str(), ttl_ms);
        let public = node.public_bytes()?;
        if !NodeIdentity::verify_frame(&public, "lease.claim", payload.as_bytes(), now_ms, &id, sig) {
            return None;
        }
        let term = match &self.current {
            Some(lease) if lease.expires_ms > now_ms && lease.holder != id => return None,
            Some(lease) => lease.term + 1,
            None => 1,
        };
        let lease = Lease { holder: id, term, expires_ms: now_ms + ttl_ms };
        self.current = Some(lease.clone());
        Some(lease)
    }

    pub fn renew(&mut self, node: &NodeIdentity, now_ms: u64, ttl_ms: u64) -> bool {
        match &mut self.current {
            Some(lease) if lease.holder == node.node_id() && lease.expires_ms > now_ms => {
                lease.expires_ms = now_ms + ttl_ms;
                true
            }
            _ => false,
        }
    }

    pub fn release(&mut self, node: &NodeIdentity) -> bool {
        match &self.current {
            Some(lease) if lease.holder == node.node_id() => { self.current = None; true }
            _ => false,
        }
    }

    pub fn leader(&self, now_ms: u64) -> Option<&Lease> {
        self.current.as_ref().filter(|l| l.expires_ms > now_ms)
    }
}

impl NodeIdentity {
    pub fn lease_claim_sig(&self, ttl_ms: u64, now_ms: u64) -> Result<String, String> {
        let payload = format!("{}|{}", self.node_id().as_str(), ttl_ms);
        self.sign_frame("lease.claim", payload.as_bytes(), now_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lease_is_exclusive_until_expiry_and_then_transferable() {
        let a = NodeIdentity::from_seed(&[31u8; 32]);
        let b = NodeIdentity::from_seed(&[32u8; 32]);
        let mut table = LeaseTable::default();
        let sig_a = a.lease_claim_sig(DEFAULT_LEASE_MS, 1_000).unwrap();
        let l1 = table.claim(&a, &sig_a, 1_000, DEFAULT_LEASE_MS).unwrap();
        assert_eq!(l1.term, 1);
        let sig_b = b.lease_claim_sig(DEFAULT_LEASE_MS, 1_001).unwrap();
        assert!(table.claim(&b, &sig_b, 1_001, DEFAULT_LEASE_MS).is_none(), "two leaders at once");
        assert!(table.renew(&a, 5_000, DEFAULT_LEASE_MS));
        assert_eq!(table.leader(10_000).unwrap().holder, a.node_id());
        assert!(table.renew(&b, 20_001, DEFAULT_LEASE_MS) == false);
        let sig_b = b.lease_claim_sig(DEFAULT_LEASE_MS, 20_001).unwrap();
        let l2 = table.claim(&b, &sig_b, 20_001, DEFAULT_LEASE_MS).unwrap();
        assert_eq!(l2.term, 2);
        assert_eq!(table.leader(20_002).unwrap().holder, b.node_id());
        assert!(table.release(&b));
        assert!(table.leader(20_003).is_none());
    }

    #[test]
    fn a_forged_claim_is_refused() {
        let a = NodeIdentity::from_seed(&[33u8; 32]);
        let b = NodeIdentity::from_seed(&[34u8; 32]);
        let mut table = LeaseTable::default();
        let sig_b = b.lease_claim_sig(DEFAULT_LEASE_MS, 1_000).unwrap();
        assert!(table.claim(&a, &sig_b, 1_000, DEFAULT_LEASE_MS).is_none());
    }
}
