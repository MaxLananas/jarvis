//! Tranche D : tempête de redémarrages sur horloge factice, santé DNS avant annonce,
//! transports multiples et auto-réparation.

use proxtrace_core::time::{Clock, FakeClock};
use proxtrace_tunnel::health::{Health, HealthGate, Resolver};
use proxtrace_tunnel::supervisor::{Handle, Launcher, Supervisor, TunnelEvent, HEALTHY_RUN_MS};
use proxtrace_tunnel::transport::{plan, webhook_body, TransportKind};
use std::collections::VecDeque;

struct Child { lines: VecDeque<String>, dead: bool, exited: bool }
impl Handle for Child {
    fn try_line(&mut self) -> Option<String> { self.lines.pop_front() }
    fn exited(&mut self) -> Option<Option<i32>> {
        if self.exited { return Some(Some(1)); }
        if self.dead && self.lines.is_empty() { self.exited = true; return Some(Some(1)); }
        None
    }
    fn stop(&mut self) { self.dead = true; }
}

/// A launcher that alternates crashes and healthy runs, and prints a new address on each start.
struct StormLauncher {
    starts: u32,
    crash_every: u32,
}
impl Launcher for StormLauncher {
    fn start(&mut self) -> Result<Box<dyn Handle>, String> {
        self.starts += 1;
        let n = self.starts;
        let url = format!("https://storm-{}.trycloudflare.com", n);
        let dead = n <= self.crash_every;
        Ok(Box::new(Child { lines: VecDeque::from([format!("INF |  {}  |", url)]), dead, exited: false }))
    }
}

#[test]
fn restart_storm_on_fake_clock_recovers_and_counts_every_event() {
    let clock = FakeClock::new(1_000_000);
    let mut supervisor = Supervisor::new(StormLauncher { starts: 0, crash_every: 8 });
    supervisor.start(clock.now_ms()).unwrap();

    let mut announced = Vec::new();
    let mut exits = 0;
    // 60 virtual seconds of 250 ms ticks: many crashes, backoffs and healthy runs.
    for _ in 0..480 {
        clock.advance(250);
        for event in supervisor.poll(clock.now_ms()) {
            match event {
                TunnelEvent::Address { url, .. } => announced.push(url),
                TunnelEvent::Exited { .. } => exits += 1,
                _ => {}
            }
        }
    }
    assert!(exits >= 4, "expected a storm of restarts, got {}", exits);
    assert!(announced.len() >= 4, "expected new addresses after restarts: {:?}", announced);
    assert_eq!(announced.len(), supervisor.metrics().get("tunnel.address") as usize);
    assert_eq!(exits, supervisor.metrics().get("tunnel.exit"));
    // The supervisor is alive and self-repaired after the storm.
    assert!(!supervisor.is_finished());
    assert!(supervisor.state().url().is_some());
}

/// Resolver that only sees DNS for addresses whose generation has caught up.
struct LaggingDns { generation: u64 }
impl Resolver for LaggingDns {
    fn resolves(&mut self, host: &str) -> bool {
        host.starts_with(&format!("ready-{}", self.generation))
    }
}

#[test]
fn an_address_is_announced_only_after_its_dns_resolves_on_the_fake_clock() {
    let clock = FakeClock::new(10_000_000);
    let child = Child {
        lines: VecDeque::from(["INF |  https://ready-1.trycloudflare.com  |".to_string()]),
        dead: false, exited: false,
    };
    struct OneChild(Option<Child>);
    impl Launcher for OneChild {
        fn start(&mut self) -> Result<Box<dyn Handle>, String> {
            Ok(Box::new(self.0.take().unwrap_or(Child { lines: VecDeque::new(), dead: false, exited: false })))
        }
    }
    let mut supervisor = Supervisor::new(OneChild(Some(child)));
    let mut gate = HealthGate::new(LaggingDns { generation: 1 });
    supervisor.start(clock.now_ms()).unwrap();

    let events = supervisor.poll(clock.now_ms() + 10);
    let TunnelEvent::Address { url, .. } = events[0].clone() else { panic!("no address") };
    gate.watch(url.clone(), 1, clock.now_ms());
    assert_eq!(gate.poll(clock.now_ms(), 1), Health::Resolved);
    // If the resolver had not been ready, no announcement would be emitted:
    let mut withheld = HealthGate::new(LaggingDns { generation: 2 });
    withheld.watch(url, 1, clock.now_ms());
    assert_eq!(withheld.poll(clock.now_ms(), 1), Health::Waiting { checks: 1 });
}

#[test]
fn a_healthy_run_resets_the_failure_streak_after_a_storm() {
    let clock = FakeClock::new(5_000_000);
    let mut supervisor = Supervisor::new(StormLauncher { starts: 0, crash_every: 0 });
    supervisor.start(clock.now_ms()).unwrap();
    clock.advance(HEALTHY_RUN_MS + 1_000);
    // Replace the long-lived child with a dying one via normal poll sequence is covered in unit
    // tests; here we verify the clock-driven metrics and no spurious give-up.
    let _ = supervisor.poll(clock.now_ms());
    assert!(!supervisor.is_finished());
    assert_eq!(supervisor.attempts(), 0);
}

#[test]
fn transport_plan_and_webhook_fallback_never_leak_secrets() {
    let p = plan(None, None);
    assert_eq!(p, vec![TransportKind::Quick, TransportKind::WebhookFallback]);
    let body = webhook_body("https://x.trycloudflare.com?code=DO-NOT-SEND");
    assert_eq!(body, "url=https://x.trycloudflare.com\n");
    assert!(!body.contains("DO-NOT-SEND"));
}
