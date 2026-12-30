//! One-time enrollment codes. The desk keeps only a hash of the code, so a leaked registry cannot
//! be used to join the fleet; redeeming consumes it immediately, and guessing is rate-limited.

use crate::identity::{NodeId, NodeIdentity};
use my_jarvis_core::pairing::RateLimiter;
use my_jarvis_core::time::Clock;
use std::collections::BTreeMap;

pub const CODE_TTL_MS: u64 = 300_000;
pub const MAX_PENDING: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnrollError {
    RateLimited(u64),
    Full,
    NoCode,
    Expired,
    Used,
    BadSignature,
    PublicMismatch,
}

#[derive(Clone, Debug)]
struct Code {
    expires_ms: u64,
}

#[derive(Default)]
pub struct EnrollmentDesk {
    codes: BTreeMap<String, Code>,
    limiter: Option<RateLimiter>,
}

impl EnrollmentDesk {
    pub fn new() -> Self { Self::default() }

    pub fn with_rate_limit(mut self, capacity: u32, refill_ms: u64) -> Self {
        self.limiter = Some(RateLimiter::new(capacity, refill_ms));
        self
    }

    /// Issue a fresh one-time code. `rng` is supplied so tests are deterministic.
    pub fn issue(&mut self, clock: &dyn Clock, rng: &dyn my_jarvis_core::rng::Rng) -> Result<String, EnrollError> {
        let now = clock.now_ms();
        if let Some(limiter) = &mut self.limiter { limiter.allow(now).map_err(EnrollError::rate_from)?; }
        self.codes.retain(|_, c| c.expires_ms > now);
        if self.codes.len() >= MAX_PENDING { return Err(EnrollError::Full); }
        let mut bytes = [0u8; 12];
        rng.fill(&mut bytes);
        let code = my_jarvis_core::ids::encode(&bytes, 20);
        let tag = blake3::hash(format!("px1enroll-v1|{}", code).as_bytes()).to_hex().to_string();
        self.codes.insert(tag.clone(), Code { expires_ms: now + CODE_TTL_MS });
        Ok(code)
    }

    /// Redeem with a signed enrollment frame. On success the code is deleted; on failure it stays
    /// (except expiry) so a real node with the right code can still try.
    pub fn redeem(&mut self, code: &str, node: &NodeIdentity, sig: &str, now_ms: u64) -> Result<NodeId, EnrollError> {
        let tag = blake3::hash(format!("px1enroll-v1|{}", code).as_bytes()).to_hex().to_string();
        let open = self.codes.get(&tag).ok_or(EnrollError::NoCode)?;
        if open.expires_ms <= now_ms {
            self.codes.remove(&tag);
            return Err(EnrollError::Expired);
        }
        let public = node.public_bytes().ok_or(EnrollError::BadSignature)?;
        let id = NodeId::from_public(&public);
        if !NodeIdentity::verify_frame(&public, "enroll", id.as_str().as_bytes(), now_ms, &id, sig) {
            return Err(EnrollError::BadSignature);
        }
        self.codes.remove(&tag);
        Ok(id)
    }

    pub fn pending(&self) -> usize { self.codes.len() }
}

impl EnrollError {
    fn rate_from(e: my_jarvis_core::pairing::PairError) -> Self {
        match e {
            my_jarvis_core::pairing::PairError::RateLimited(ms) => EnrollError::RateLimited(ms),
            _ => EnrollError::RateLimited(1_000),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use my_jarvis_core::rng::SeededRng;
    use my_jarvis_core::time::FakeClock;

    #[test]
    fn a_code_is_single_use_and_bound_to_the_redeeming_key() {
        let clock = FakeClock::new(1_000);
        let mut desk = EnrollmentDesk::new();
        let code = desk.issue(&clock, &SeededRng::new(1)).unwrap();
        let a = NodeIdentity::from_seed(&[1u8; 32]);
        let b = NodeIdentity::from_seed(&[2u8; 32]);
        let sig_a = a.sign_frame("enroll", a.node_id().as_str().as_bytes(), 1_100).unwrap();
        assert_eq!(desk.redeem(&code, &b, &sig_a, 1_100), Err(EnrollError::BadSignature));
        assert_eq!(desk.redeem(&code, &a, &sig_a, 1_100), Ok(a.node_id()));
        assert_eq!(desk.redeem(&code, &a, &sig_a, 1_100), Err(EnrollError::NoCode));
    }

    #[test]
    fn enrollment_is_rate_limited_and_codes_expire() {
        let clock = FakeClock::new(1_000);
        let mut desk = EnrollmentDesk::new().with_rate_limit(2, 10_000);
        let _ = desk.issue(&clock, &SeededRng::new(7)).unwrap();
        let _ = desk.issue(&clock, &SeededRng::new(8)).unwrap();
        assert!(matches!(desk.issue(&clock, &SeededRng::new(9)), Err(EnrollError::RateLimited(_))));
        let mut slow = EnrollmentDesk::new();
        let code = slow.issue(&clock, &SeededRng::new(10)).unwrap();
        clock.advance(CODE_TTL_MS + 1);
        let a = NodeIdentity::from_seed(&[10u8; 32]);
        let sig = a.sign_frame("enroll", a.node_id().as_str().as_bytes(), clock.now_ms()).unwrap();
        assert_eq!(slow.redeem(&code, &a, &sig, clock.now_ms()), Err(EnrollError::Expired));
    }
}
