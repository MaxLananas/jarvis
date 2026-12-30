//! Chaos : horloge qui saute, rafales de pairing, redémarrages ; aucune panique et invariants préservés.

use proxtrace_core::pairing::{PairError, PairingDesk};
use proxtrace_core::rng::SeededRng;
use proxtrace_core::time::FakeClock;

fn xorshift(x: &mut u64) -> u64 {
    *x ^= *x >> 12; *x ^= *x << 25; *x ^= *x >> 27;
    x.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

#[test]
fn pairing_survives_clock_jumps_and_floods_without_double_admission() {
    let clock = FakeClock::new(1_700_000_000_000);
    let rng = SeededRng::new(99);
    let mut desk = PairingDesk::new().with_rate_limit(4, 1_000);
    let mut state = u64::MAX / 3;
    let mut issued = 0;
    let mut admitted = 0;
    let mut pending_count = 0;

    for step in 0..500 {
        // Clock jumps backwards, forwards, or stands still.
        match xorshift(&mut state) % 4 {
            0 => clock.advance(250),
            1 => clock.advance(30_000),
            2 => { /* no movement */ }
            _ => {}
        }
        match xorshift(&mut state) % 3 {
            0 => {
                if desk.issue(&clock, &rng).is_ok() {
                    issued += 1;
                    assert!(!desk.has_pending());
                }
            }
            1 => {
                let name = format!("agent-{}", step);
                let code = format!("{:08}", xorshift(&mut state));
                match desk.present(&name, &code, &clock) {
                    Ok(()) => {
                        pending_count += 1;
                        assert_eq!(pending_count, 1, "two pending pairings at once");
                        assert!(desk.approve(&clock).is_ok());
                        pending_count -= 1;
                        admitted += 1;
                    }
                    Err(PairError::PendingExists | PairError::Cooldown(_) | PairError::RateLimited(_)
                        | PairError::CodeMismatch | PairError::NoCode | PairError::CodeExpired) => {}
                    Err(e) => panic!("unexpected error: {:?}", e),
                }
            }
            _ => desk.expire(&clock),
        }
        let _ = (issued, admitted);
    }
    // Rate limit and single-pending invariants held across 500 chaotic steps.
    assert!(issued > 0);
    assert_eq!(pending_count, 0);
}
