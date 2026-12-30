//! Time behind a trait, so budgets, deadlines and eval timings are testable
//! without sleeping or depending on the wall clock (pattern taken from
//! `proxtrace-core::time`, ideas also in pi-mono's runtime — MIT).

use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// A clock returning milliseconds since the Unix epoch.
pub trait Clock: Send + Sync {
    fn now_ms(&self) -> i64;
}

/// The real clock (std only; no chrono needed for millisecond stamps).
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }
}

/// A clock that only moves when told to. The backbone of deterministic
/// offline evals: a fake provider advances it by a scripted amount and the
/// eval measures exactly that, never real elapsed time.
pub struct FakeClock {
    now: AtomicI64,
}

impl FakeClock {
    pub fn new(start_ms: i64) -> FakeClock {
        FakeClock { now: AtomicI64::new(start_ms) }
    }

    pub fn advance(&self, ms: i64) {
        self.now.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for FakeClock {
    fn now_ms(&self) -> i64 {
        self.now.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_clock_is_epoch_millis() {
        assert!(SystemClock.now_ms() > 1_000_000_000_000);
    }

    #[test]
    fn fake_clock_only_moves_when_told() {
        let c = FakeClock::new(100);
        assert_eq!(c.now_ms(), 100);
        c.advance(25);
        assert_eq!(c.now_ms(), 125);
    }
}
