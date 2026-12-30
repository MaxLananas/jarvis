//! Signed requests. The agent holds the private key and never sends it.
//!
//! What the signature covers: method, path, the hash of the body, the timestamp, the nonce, and the session id.
//! Anything left out is a field an attacker may edit. What it does not cover: the tunnel address, because the
//! address is public and authorization may never depend on it.

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use std::collections::{BTreeMap, VecDeque};

pub const SIGNING_SCHEME: &str = "px1sig-v1";
pub const DEFAULT_SKEW_MS: u64 = 30_000;
pub const NONCE_TTL_MS: u64 = 120_000;

pub struct AgentKey {
    signing: SigningKey,
}

impl AgentKey {
    /// Built from a seed the caller obtained from the random source, so this module needs no generator of its own.
    pub fn from_seed(seed: &[u8; 32]) -> Self {
        AgentKey { signing: SigningKey::from_bytes(seed) }
    }

    pub fn public(&self) -> VerifyingKey {
        self.signing.verifying_key()
    }

    pub fn public_bytes(&self) -> [u8; 32] {
        self.signing.verifying_key().to_bytes()
    }

    pub fn sign(&self, req: &mut SignedRequest) {
        if !well_formed(req) {
            req.sig.clear();
            return;
        }
        let msg = canonical(req);
        let sig = self.signing.sign(msg.as_bytes());
        req.sig = b64_encode(&sig.to_bytes());
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedRequest {
    pub method: String,
    pub path: String,
    pub body: Vec<u8>,
    pub ts_ms: u64,
    pub nonce: String,
    pub session_id: String,
    pub sig: String,
}

impl SignedRequest {
    pub fn new(method: &str, path: &str, body: &[u8], ts_ms: u64, nonce: &str, session_id: &str) -> Self {
        SignedRequest {
            method: method.to_string(),
            path: path.to_string(),
            body: body.to_vec(),
            ts_ms,
            nonce: nonce.to_string(),
            session_id: session_id.to_string(),
            sig: String::new(),
        }
    }
}

/// Escape the delimiter and control characters so two different requests can never share one
/// canonical string. For ordinary fields this returns the exact original bytes (px1sig-v1 wire
/// compatibility), and any control character is refused before signature verification.
fn escape_field(field: &str) -> String {
    if !field.bytes().any(|b| b < 0x20 || b == b'%' || b == b'|') {
        return field.to_string();
    }
    let mut out = String::with_capacity(field.len());
    for ch in field.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            '|' => out.push_str("%7C"),
            c if (c as u32) < 0x20 => out.push_str(&format!("%{:02X}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

pub fn canonical(req: &SignedRequest) -> String {
    let body_hash = blake3::hash(&req.body).to_hex().to_string();
    format!(
        "{}\n{}\n{}\n{}\n{}\n{}\n{}",
        SIGNING_SCHEME,
        escape_field(&req.method),
        escape_field(&req.path),
        body_hash,
        req.ts_ms,
        escape_field(&req.nonce),
        escape_field(&req.session_id)
    )
}

/// A request whose canonical fields contain control characters is never signed or accepted,
/// even with escaping: such bytes are a malleability / log-injection vector.
pub fn well_formed(req: &SignedRequest) -> bool {
    [&req.method, &req.path, &req.nonce, &req.session_id]
        .iter()
        .all(|f| !f.is_empty() && !f.bytes().any(|b| b < 0x20 || b == 0x7f || b == b'|'))
}

/// One refusal, for every reason. The caller is told nothing about which part was wrong, because the difference
/// between "wrong key" and "wrong session" is a probe the app should not answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthError {
    reason: &'static str,
}

impl AuthError {
    pub fn code(&self) -> &'static str {
        crate::wire::codes::AUTH_BAD_SIGNATURE
    }
    /// Local only. Goes in the audit log, never on the wire.
    pub fn reason(&self) -> &'static str {
        self.reason
    }
    fn new(reason: &'static str) -> Self {
        AuthError { reason }
    }
}

pub fn verify(
    public: &VerifyingKey,
    expected_session: &str,
    req: &SignedRequest,
    now_ms: u64,
    skew_ms: u64,
    nonces: &mut NonceCache,
) -> Result<(), AuthError> {
    if !well_formed(req) {
        return Err(AuthError::new("control character in canonical field"));
    }
    if req.session_id != expected_session {
        return Err(AuthError::new("wrong session"));
    }
    if now_ms.saturating_sub(req.ts_ms) > skew_ms || req.ts_ms.saturating_sub(now_ms) > skew_ms {
        return Err(AuthError::new("timestamp outside the window"));
    }
    if nonces.seen(&req.nonce, now_ms) {
        return Err(AuthError::new("nonce reused"));
    }
    if req.sig.is_empty() {
        return Err(AuthError::new("unsigned"));
    }
    let sig_bytes = match b64_decode(&req.sig) {
        Some(b) if b.len() == 64 => b,
        _ => return Err(AuthError::new("signature not readable")),
    };
    let mut arr = [0u8; 64];
    arr.copy_from_slice(&sig_bytes);
    let signature = Signature::from_bytes(&arr);
    let msg = canonical(req);
    if public.verify(msg.as_bytes(), &signature).is_err() {
        return Err(AuthError::new("signature invalid"));
    }
    // Only remembered after the signature holds, so a forged nonce cannot fill the cache.
    nonces.remember(&req.nonce, now_ms);
    Ok(())
}

/// Replay protection. A nonce is remembered for longer than the timestamp window is wide.
#[derive(Default)]
pub struct NonceCache {
    seen: BTreeMap<String, u64>,
}

impl NonceCache {
    pub fn new() -> Self {
        NonceCache { seen: BTreeMap::new() }
    }

    fn evict(&mut self, now_ms: u64) {
        self.seen.retain(|_, expires| *expires >= now_ms);
    }

    pub fn seen(&mut self, nonce: &str, now_ms: u64) -> bool {
        self.evict(now_ms);
        self.seen.contains_key(nonce)
    }

    pub fn remember(&mut self, nonce: &str, now_ms: u64) {
        self.seen.insert(nonce.to_string(), now_ms + NONCE_TTL_MS);
    }

    /// Rebuild the anti-replay set from an append-only nonce journal across process restarts.
    pub fn from_lines(lines: &[String]) -> Self {
        let mut cache = NonceCache::new();
        for line in lines {
            if let Some((nonce, expires)) = line.trim().split_once(' ') {
                if let Ok(expires) = expires.parse::<u64>() {
                    if !nonce.is_empty() && !nonce.contains(' ') {
                        cache.seen.insert(nonce.to_string(), expires);
                    }
                }
            }
        }
        cache
    }

    /// The line to append (and flush) before acting on an accepted request.
    pub fn journal_line(nonce: &str, now_ms: u64) -> String {
        format!("{} {}", nonce, now_ms.saturating_add(NONCE_TTL_MS))
    }

    pub fn len(&self) -> usize {
        self.seen.len()
    }

    pub fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64_encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(B64[((n >> 18) & 63) as usize] as char);
        out.push(B64[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { B64[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[(n & 63) as usize] as char } else { '=' });
    }
    out
}

pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let bytes = s.as_bytes();
    if bytes.len() % 4 != 0 {
        return None;
    }
    let pad = bytes.iter().rev().take_while(|&&b| b == b'=').count();
    if pad > 2 {
        return None;
    }
    let data = &bytes[..bytes.len() - pad];
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    let mut out = Vec::with_capacity(data.len() * 3 / 4);
    for &ch in data {
        let idx = B64.iter().position(|c| *c == ch)? as u32;
        acc = (acc << 6) | idx;
        bits += 6;
        if bits >= 8 {
            out.push((acc >> (bits - 8)) as u8);
            bits -= 8;
        }
    }
    // Non-zero trailing bits are non-canonical base64.
    if bits > 0 && (acc & ((1u32 << bits) - 1)) != 0 {
        return None;
    }
    Some(out)
}

/// Measured, bounded clock tolerance. We observe the client/server offset over recent signed
/// requests and keep the acceptance window inside `MIN_SKEW_MS..=DEFAULT_SKEW_MS`: a client whose
/// clock is far off is reported in observability, and no request is ever accepted outside the bound.
pub struct SkewTracker {
    offsets: VecDeque<i64>,
    pub skew_ms: u64,
}

impl Default for SkewTracker {
    fn default() -> Self {
        SkewTracker { offsets: VecDeque::new(), skew_ms: DEFAULT_SKEW_MS }
    }
}

impl SkewTracker {
    pub const MIN_SKEW_MS: u64 = 15_000;
    pub const MAX_SAMPLES: usize = 32;

    pub fn observe(&mut self, local_ms: u64, client_ms: u64) -> i64 {
        let offset = (client_ms as i64).saturating_sub(local_ms as i64);
        self.offsets.push_back(offset);
        if self.offsets.len() > Self::MAX_SAMPLES {
            self.offsets.pop_front();
        }
        let mut sorted: Vec<i64> = self.offsets.iter().copied().collect();
        sorted.sort_unstable();
        let median = sorted[sorted.len() / 2].unsigned_abs();
        // Floor keeps the window usable for ordinary NTP jitter; ceiling never exceeds the spec.
        self.skew_ms = median.saturating_add(5_000).clamp(Self::MIN_SKEW_MS, DEFAULT_SKEW_MS);
        offset
    }

    pub fn median_offset_ms(&self) -> i64 {
        let mut sorted: Vec<i64> = self.offsets.iter().copied().collect();
        sorted.sort_unstable();
        sorted.get(sorted.len() / 2).copied().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> AgentKey {
        AgentKey::from_seed(&[7u8; 32])
    }

    #[test]
    fn round_trip_base64() {
        let data = b"the quick brown fox jumps over the lazy dog, and then keeps going".to_vec();
        assert_eq!(b64_decode(&b64_encode(&data)).unwrap(), data);
    }

    #[test]
    fn a_good_signature_verifies_once() {
        let k = key();
        let mut req = SignedRequest::new("POST", "/v1/call", b"{}", 1_000, "N1", "ses_x");
        k.sign(&mut req);
        let mut cache = NonceCache::new();
        assert!(verify(&k.public(), "ses_x", &req, 1_000, DEFAULT_SKEW_MS, &mut cache).is_ok());
        // Same nonce again is a replay.
        assert!(verify(&k.public(), "ses_x", &req, 1_000, DEFAULT_SKEW_MS, &mut cache).is_err());
    }

    #[test]
    fn an_edited_body_fails() {
        let k = key();
        let mut req = SignedRequest::new("POST", "/v1/call", b"{}", 1_000, "N2", "ses_x");
        k.sign(&mut req);
        req.body = b"{ \"path\": \"../../etc/passwd\" }".to_vec();
        let mut cache = NonceCache::new();
        assert_eq!(verify(&k.public(), "ses_x", &req, 1_000, DEFAULT_SKEW_MS, &mut cache).unwrap_err().reason(), "signature invalid");
    }

    #[test]
    fn an_old_timestamp_fails() {
        let k = key();
        let mut req = SignedRequest::new("GET", "/v1/tools", b"", 1_000, "N3", "ses_x");
        k.sign(&mut req);
        let mut cache = NonceCache::new();
        assert!(verify(&k.public(), "ses_x", &req, 60_000, DEFAULT_SKEW_MS, &mut cache).is_err());
    }

    #[test]
    fn another_session_fails() {
        let k = key();
        let mut req = SignedRequest::new("GET", "/v1/tools", b"", 1_000, "N4", "ses_old");
        k.sign(&mut req);
        let mut cache = NonceCache::new();
        assert_eq!(verify(&k.public(), "ses_new", &req, 1_000, DEFAULT_SKEW_MS, &mut cache).unwrap_err().reason(), "wrong session");
    }

    #[test]
    fn a_different_key_fails() {
        let k = key();
        let other = AgentKey::from_seed(&[9u8; 32]);
        let mut req = SignedRequest::new("GET", "/v1/tools", b"", 1_000, "N5", "ses_x");
        k.sign(&mut req);
        let mut cache = NonceCache::new();
        assert!(verify(&other.public(), "ses_x", &req, 1_000, DEFAULT_SKEW_MS, &mut cache).is_err());
    }

    /// Every refusal reports the same code, so the wire never says which part was wrong.
    #[test]
    fn every_refusal_looks_the_same_on_the_wire() {
        let k = key();
        let mut cache = NonceCache::new();
        let mut good = SignedRequest::new("GET", "/v1/x", b"", 1_000, "N6", "ses_x");
        k.sign(&mut good);

        let mut bad_sig = good.clone();
        bad_sig.sig = b64_encode(&[0u8; 64]);
        let mut cross = good.clone();
        cross.session_id = "ses_other".to_string();

        let a = verify(&k.public(), "ses_x", &bad_sig, 1_000, DEFAULT_SKEW_MS, &mut cache).unwrap_err();
        let b = verify(&k.public(), "ses_x", &cross, 1_000, DEFAULT_SKEW_MS, &mut cache).unwrap_err();
        assert_eq!(a.code(), b.code());
    }
}
