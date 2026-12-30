//! Before/after eval demo: the same starter suite run fragile
//! (max_attempts=1, no self-correction) vs harness default (attempts=3
//! with verification gates). Numbers are deterministic (fake provider +
//! fake clock), so this output is safe to paste into a PR.
//!
//! Run: cargo run -p my-jarvis-harness --example eval_demo

use my_jarvis_harness::evals::{regressions_vs, run_evals, starter_suite, Gate};
use my_jarvis_harness::planner::Budget;
use my_jarvis_harness::tools::builtin_registry;

fn main() {
    let before = run_evals("starter@attempts=1", &starter_suite(1), &|r| builtin_registry(r), &Budget::default())
        .expect("before suite");
    let after = run_evals("starter@attempts=3", &starter_suite(3), &|r| builtin_registry(r), &Budget::default())
        .expect("after suite");
    println!("AVANT  {}", before.summary());
    println!("APRES  {}", after.summary());
    for t in &after.tasks {
        println!("  {} {} tokens={} ms={} steps={}", if t.ok { "PASS" } else { "FAIL" }, t.id, t.tokens, t.ms, t.steps_executed);
    }
    let gate = Gate { min_pass_rate: 1.0, max_avg_tokens: 100_000.0, max_avg_ms: 100_000.0 };
    match gate.check(&after) {
        Ok(()) => println!("gate: PASS"),
        Err(v) => println!("gate: BLOCKED {v:?}"),
    }
    let regs = regressions_vs(&before, &after, 0.0, 10.0);
    if regs.is_empty() {
        println!("regressions vs before: none");
    } else {
        for r in &regs {
            println!("regression: {r}");
        }
    }
}
