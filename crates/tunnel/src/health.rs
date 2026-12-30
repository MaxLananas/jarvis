//! Generalized DNS-readiness gate: never announce a tunnel URL before its name actually resolves.
//!
//! `crates/jarvis/src/gateway.rs` had this check inline for one caller (100 × 3 s, real `to_socket_addrs`,
//! abort if the session generation moved). Here the same rule is a poll-based, dependency-free state machine
//! with an injected resolver and clock, so every transport can use it and fake-clock tests can drive it.
//!
//! ponytail: fixed 100 checks × 3 000 ms (5 min ceiling), identical to the existing gateway behavior;
//! lift only if Cloudflare's propagation window changes measurably.

use crate::address;
use my_jarvis_core::time::{Clock, SystemClock};

pub const CHECK_INTERVAL_MS: u64 = 3_000;
pub const MAX_CHECKS: u32 = 100;

/// Real DNS resolution, IPv4 and IPv6, on port 443.
pub trait Resolver: Send {
    fn resolves(&mut self, host: &str) -> bool;
}

#[derive(Default)]
pub struct SystemResolver;

impl Resolver for SystemResolver {
    fn resolves(&mut self, host: &str) -> bool {
        use std::net::ToSocketAddrs;
        (host, 443u16).to_socket_addrs().map(|mut it| it.next().is_some()).unwrap_or(false)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Health {
    /// Waiting for DNS, `checks` attempts spent so far.
    Waiting { checks: u32 },
    /// DNS resolved: the URL is safe to announce.
    Resolved,
    /// Still unresolved after the ceiling: say so rather than publishing a dead address.
    TimedOut,
    /// The candidate disappeared (generation changed, address rotated, supervisor stopped).
    Abandoned,
}

/// One candidate URL, checked against a resolver on a clock. Call `poll(now_ms, generation)` on a timer;
/// it never blocks and never sleeps.
pub struct HealthGate<R: Resolver> {
    resolver: R,
    url: Option<String>,
    generation: u64,
    checks: u32,
    next_check_ms: u64,
}

impl<R: Resolver> HealthGate<R> {
    pub fn new(resolver: R) -> Self {
        HealthGate { resolver, url: None, generation: 0, checks: 0, next_check_ms: 0 }
    }

    /// Watch a new candidate. A different generation or URL drops the old one immediately.
    pub fn watch(&mut self, url: String, generation: u64, now_ms: u64) {
        self.url = Some(url);
        self.generation = generation;
        self.checks = 0;
        self.next_check_ms = now_ms;
    }

    pub fn clear(&mut self) {
        self.url = None;
    }

    /// Check once when due. `current_generation` lets the caller abandon a stale candidate even if
    /// `watch` was not called again.
    pub fn poll(&mut self, now_ms: u64, current_generation: u64) -> Health {
        let Some(url) = self.url.clone() else { return Health::Abandoned };
        if current_generation != self.generation {
            self.url = None;
            return Health::Abandoned;
        }
        if now_ms < self.next_check_ms {
            return Health::Waiting { checks: self.checks };
        }
        if self.checks >= MAX_CHECKS {
            self.url = None;
            return Health::TimedOut;
        }
        self.checks += 1;
        self.next_check_ms = now_ms + CHECK_INTERVAL_MS;
        let host = address::host(&url);
        if self.resolver.resolves(host) {
            self.url = None;
            Health::Resolved
        } else if self.checks >= MAX_CHECKS {
            self.url = None;
            Health::TimedOut
        } else {
            Health::Waiting { checks: self.checks }
        }
    }

    /// Blocking equivalent for a one-shot announcement path, reusing the exact same state machine.
    pub fn wait<C: Clock>(mut self, clock: &C, generation: u64, mut on_tick: impl FnMut()) -> Health {
        loop {
            let now = clock.now_ms();
            match self.poll(now, generation) {
                Health::Waiting { .. } => {
                    on_tick();
                    std::thread::sleep(std::time::Duration::from_millis(CHECK_INTERVAL_MS.min(50)));
                }
                done => return done,
            }
        }
    }
}

pub fn system_gate() -> HealthGate<SystemResolver> {
    HealthGate::new(SystemResolver)
}

/// Convenience for callers that want the default real clock and resolver.
pub fn wait_resolvable(url: &str, generation: u64, on_tick: impl FnMut()) -> Health {
    let mut gate = system_gate();
    gate.watch(url.to_string(), generation, SystemClock.now_ms());
    gate.wait(&SystemClock, generation, on_tick)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeResolver { ready_at: u32 }
    impl Resolver for FakeResolver {
        fn resolves(&mut self, _host: &str) -> bool { self.checks_ok() }
    }
    impl FakeResolver {
        fn checks_ok(&self) -> bool { self.ready_at == 0 }
    }

    #[test]
    fn an_address_is_not_resolved_until_dns_says_so() {
        let mut gate = HealthGate::new(FakeResolver { ready_at: 0 });
        gate.watch("https://a-b.trycloudflare.com".into(), 1, 0);
        assert_eq!(gate.poll(0, 1), Health::Resolved);
        assert_eq!(gate.poll(1, 1), Health::Abandoned);
    }

    #[test]
    fn a_generation_change_abandons_a_stale_candidate() {
        let mut gate = HealthGate::new(FakeResolver { ready_at: 99 });
        gate.watch("https://a-b.trycloudflare.com".into(), 1, 0);
        assert_eq!(gate.poll(0, 2), Health::Abandoned);
    }

    #[test]
    fn an_unresolvable_address_times_out_after_the_ceiling() {
        struct Never;
        impl Resolver for Never { fn resolves(&mut self, _: &str) -> bool { false } }
        let mut gate = HealthGate::new(Never);
        gate.watch("https://a-b.trycloudflare.com".into(), 1, 0);
        let mut now = 0;
        let mut result = Health::Waiting { checks: 0 };
        for _ in 0..MAX_CHECKS + 2 {
            result = gate.poll(now, 1);
            if !matches!(result, Health::Waiting { .. }) { break }
            now += CHECK_INTERVAL_MS;
        }
        assert_eq!(result, Health::TimedOut);
    }
}
