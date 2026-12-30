//! LAN discovery (minimal mDNS PTR/TXT packet) plus a manual peer registry.
//!
//! ponytail: one PTR + one TXT record carrying the node id and a public-key fingerprint, no full
//! DNS-SD resolver. Lift if multi-service discovery or IPv6-only networks are needed. No secret,
//! key, code or URL is placed in the TXT record.

use crate::identity::NodeId;
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};

pub const MDNS_GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
pub const MDNS_PORT: u16 = 5353;
pub const SERVICE: &str = "_px1fleet._udp.local";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub id: NodeId,
    pub addr: SocketAddr,
    pub fingerprint: String,
}

/// Encode our one PTR-style answer: `<SERVICE>|<node>|<ip:port>|<fingerprint>` in a TXT string,
/// prefixed with a fixed mDNS-ish header so unrelated LAN traffic is ignored.
pub fn encode_beacon(peer: &Peer) -> Vec<u8> {
    format!("PX1MDNS1|{}\n{}\t{}\t{}\t{}", SERVICE, peer.id.as_str(), peer.addr, peer.fingerprint, SERVICE).into_bytes()
}

pub fn decode_beacon(packet: &[u8]) -> Option<Peer> {
    let text = std::str::from_utf8(packet).ok()?;
    let (magic, rest) = text.split_once('\n')?;
    if magic != format!("PX1MDNS1|{}", SERVICE) { return None; }
    let line = rest.lines().next()?;
    let mut parts = line.split('\t');
    let id = parts.next()?;
    let addr = parts.next()?.parse::<SocketAddr>().ok()?;
    let fingerprint = parts.next()?;
    if fingerprint.len() != 16 || !fingerprint.chars().all(|c| c.is_ascii_hexdigit()) { return None; }
    if !id.chars().all(|c| c.is_ascii_hexdigit()) || id.is_empty() { return None; }
    Some(Peer { id: NodeId(id.to_string()), addr, fingerprint: fingerprint.to_string() })
}

/// Manual registry plus optional multicast LAN beacons.
#[derive(Default)]
pub struct Discovery {
    manual: BTreeMap<NodeId, Peer>,
    seen: BTreeMap<NodeId, Peer>,
}

impl Discovery {
    pub fn add_manual(&mut self, peer: Peer) {
        self.manual.insert(peer.id.clone(), peer);
    }

    pub fn observe(&mut self, packet: &[u8]) -> Option<Peer> {
        let peer = decode_beacon(packet)?;
        self.seen.insert(peer.id.clone(), peer.clone());
        Some(peer)
    }

    pub fn peers(&self) -> Vec<Peer> {
        let mut all = self.seen.clone();
        all.extend(self.manual.clone());
        all.into_values().collect()
    }

    /// Best-effort multicast announcement on the LAN. Inaccessible networks are reported, never fatal.
    pub fn announce(&self, peer: &Peer) -> Result<(), String> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(|e| e.to_string())?;
        socket.send_to(&encode_beacon(peer), (MDNS_GROUP, MDNS_PORT)).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn fingerprint(node: &NodeId) -> String {
        blake3::hash(node.as_str().as_bytes()).to_hex().to_string()[..16].to_string()
    }

    pub fn local_peer(node: &NodeId, port: u16) -> Peer {
        Peer {
            id: node.clone(),
            addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port),
            fingerprint: Self::fingerprint(node),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beacon_round_trips_and_rejects_garbage() {
        let node = NodeId("a".repeat(64));
        let peer = Discovery::local_peer(&node, 8765);
        let wire = encode_beacon(&peer);
        assert_eq!(decode_beacon(&wire), Some(peer));
        assert_eq!(decode_beacon(b"PX1MDNS1|_px1fleet._udp.local\nother\t1.2.3.4:80\tabc\t_x"), None);
        assert_eq!(decode_beacon(b"GARBAGE"), None);
    }

    #[test]
    fn manual_peers_merge_with_discovered_ones() {
        let mut d = Discovery::default();
        let a = Discovery::local_peer(&NodeId("a".repeat(64)), 8765);
        let b = Discovery::local_peer(&NodeId("b".repeat(64)), 8766);
        d.add_manual(a.clone());
        assert!(d.observe(&encode_beacon(&b)).is_some());
        let peers = d.peers();
        assert_eq!(peers.len(), 2);
        assert!(peers.contains(&a));
        assert!(peers.contains(&b));
    }
}
