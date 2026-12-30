//! Stable Ed25519 identity per fleet node. The node id is a hash of the public key, so nobody can
//! choose a vanity id that collides with another node's key.

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};

pub const FRAME_SCHEME: &str = "px1fleet-v1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeIdentity {
    /// Public Ed25519 key, base64. The private half never leaves the process.
    pub public: String,
    #[serde(default, skip_serializing)]
    pub secret: Option<[u8; 32]>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(pub String);

impl NodeId {
    pub fn from_public(public: &[u8; 32]) -> Self {
        NodeId(blake3::hash(public).to_hex().to_string())
    }

    pub fn from_b64(s: &str) -> Option<Self> {
        let bytes = my_jarvis_core::auth::b64_decode(s)?;
        let arr: [u8; 32] = bytes.try_into().ok()?;
        Some(NodeId::from_public(&arr))
    }

    pub fn as_str(&self) -> &str { &self.0 }
}

impl NodeIdentity {
    pub fn from_seed(seed: &[u8; 32]) -> Self {
        let key = SigningKey::from_bytes(seed);
        NodeIdentity {
            public: my_jarvis_core::auth::b64_encode(&key.verifying_key().to_bytes()),
            secret: Some(*seed),
        }
    }

    pub fn generate() -> Self {
        use my_jarvis_core::rng::{OsRng, Rng};
        let mut seed = [0u8; 32];
        OsRng.fill(&mut seed);
        Self::from_seed(&seed)
    }

    pub fn node_id(&self) -> NodeId {
        let public = self.public_bytes().expect("public key is valid base64");
        NodeId::from_public(&public)
    }

    pub fn public_bytes(&self) -> Option<[u8; 32]> {
        let bytes = my_jarvis_core::auth::b64_decode(&self.public)?;
        bytes.try_into().ok()
    }

    pub fn verifying_key(&self) -> Option<VerifyingKey> {
        VerifyingKey::from_bytes(&self.public_bytes()?).ok()
    }

    /// Canonical frame bound to a kind, a payload and a timestamp; domain separated from px1sig-v1.
    pub fn sign_frame(&self, kind: &str, payload: &[u8], now_ms: u64) -> Result<String, String> {
        let seed = self.secret.ok_or("no signing key")?;
        let msg = frame_message(kind, payload, now_ms, self.node_id().as_str());
        let sig = SigningKey::from_bytes(&seed).sign(msg.as_bytes());
        Ok(my_jarvis_core::auth::b64_encode(&sig.to_bytes()))
    }

    pub fn verify_frame(public: &[u8; 32], kind: &str, payload: &[u8], now_ms: u64, node: &NodeId, sig: &str) -> bool {
        let Ok(key) = VerifyingKey::from_bytes(public) else { return false };
        let Some(bytes) = my_jarvis_core::auth::b64_decode(sig) else { return false };
        let Ok(arr): Result<[u8; 64], _> = bytes.as_slice().try_into() else { return false };
        let msg = frame_message(kind, payload, now_ms, node.as_str());
        key.verify(msg.as_bytes(), &Signature::from_bytes(&arr)).is_ok()
    }
}

fn frame_message(kind: &str, payload: &[u8], now_ms: u64, node: &str) -> String {
    format!("{}\n{}\n{}\n{}\n{}", FRAME_SCHEME, kind, blake3::hash(payload).to_hex().to_string(), now_ms, node)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_is_stable_and_signatures_are_bound_to_kind_and_time() {
        let a = NodeIdentity::from_seed(&[3u8; 32]);
        let b = NodeIdentity::from_seed(&[4u8; 32]);
        assert_eq!(a.node_id(), NodeIdentity::from_seed(&[3u8; 32]).node_id());
        assert_ne!(a.node_id(), b.node_id());
        let sig = a.sign_frame("heartbeat", b"alive", 1000).unwrap();
        let public = a.public_bytes().unwrap();
        assert!(NodeIdentity::verify_frame(&public, "heartbeat", b"alive", 1000, &a.node_id(), &sig));
        assert!(!NodeIdentity::verify_frame(&public, "enroll", b"alive", 1000, &a.node_id(), &sig));
        assert!(!NodeIdentity::verify_frame(&public, "heartbeat", b"dead", 1000, &a.node_id(), &sig));
        assert!(!NodeIdentity::verify_frame(&public, "heartbeat", b"alive", 1001, &a.node_id(), &sig));
        assert!(!NodeIdentity::verify_frame(&b.public_bytes().unwrap(), "heartbeat", b"alive", 1000, &a.node_id(), &sig));
    }
}
