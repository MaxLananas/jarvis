//! Route an act to the online node that can perform it, with least load and deterministic tie-break.

use crate::identity::NodeId;
use crate::presence::PresenceTable;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RouteError {
    NoCapableNode(String),
}

pub fn pick(presence: &mut PresenceTable, cap: &str, now_ms: u64) -> Result<NodeId, RouteError> {
    presence.expire(now_ms);
    // Deterministic: lowest load, then lowest node id.
    let chosen = presence.online()
        .filter(|(_, hb)| hb.caps.iter().any(|c| c == cap))
        .min_by_key(|(id, hb)| (hb.load, id.as_str().to_string()))
        .map(|(id, _)| id.clone());
    chosen.ok_or_else(|| RouteError::NoCapableNode(cap.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::NodeIdentity;
    use crate::presence::Heartbeat;

    #[test]
    fn routes_to_the_capable_node_with_the_lowest_load() {
        let a = NodeIdentity::from_seed(&[11u8; 32]);
        let b = NodeIdentity::from_seed(&[12u8; 32]);
        let c = NodeIdentity::from_seed(&[13u8; 32]);
        let mut table = PresenceTable::default();
        assert!(table.record(Heartbeat::sign(&a, vec!["fs.read".into()], 9, 1_000).unwrap(), 1_000));
        assert!(table.record(Heartbeat::sign(&b, vec!["fs.read".into()], 2, 1_000).unwrap(), 1_000));
        assert!(table.record(Heartbeat::sign(&c, vec!["host.exec".into()], 0, 1_000).unwrap(), 1_000));
        assert_eq!(pick(&mut table, "fs.read", 1_000), Ok(b.node_id()));
        assert_eq!(pick(&mut table, "host.exec", 1_000), Ok(c.node_id()));
        assert!(matches!(pick(&mut table, "gpu.train", 1_000), Err(RouteError::NoCapableNode(_))));
        table.expire(100_000);
        assert!(matches!(pick(&mut table, "fs.read", 100_000), Err(RouteError::NoCapableNode(_))));
    }
}
