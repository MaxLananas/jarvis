//! Eval gate demo (the `harness` CI job runs this and it BLOCKS on
//! failure — exit code 1 when a gate tripped):
//!
//! 1. Starter suite: fragile loop (attempts=1) vs harness default
//!    (attempts=3 + verification gates) — the historical before/after.
//! 2. Suite v2 (35 tasks): naive loop (one attempt, no verification)
//!    vs the planner, same tasks/tools/budgets. Numbers are
//!    deterministic (scripted/cassette providers + fake clock), so this
//!    output is safe to paste into a PR.
//!
//! Run: cargo run -p proxtrace-harness --example eval_demo

use proxtrace_harness::codetools::production_registry;
use proxtrace_harness::evals::{naive_suite, regressions_vs, run_evals, starter_suite, suite_v2, Gate};
use proxtrace_harness::planner::Budget;
use proxtrace_harness::tools::builtin_registry;

fn main() {
    let mut blocked = false;

    let before = run_evals("starter@attempts=1", &starter_suite(1), &|r| builtin_registry(r), &Budget::default()).expect("before suite");
    let after = run_evals("starter@attempts=3", &starter_suite(3), &|r| builtin_registry(r), &Budget::default()).expect("after suite");
    println!("AVANT  {}", before.summary());
    println!("APRES  {}", after.summary());
    for t in &after.tasks {
        println!("  {} {} tokens={} ms={} steps={}", if t.ok { "PASS" } else { "FAIL" }, t.id, t.tokens, t.ms, t.steps_executed);
    }
    let gate = Gate { min_pass_rate: 1.0, max_avg_tokens: 100_000.0, max_avg_ms: 100_000.0 };
    match gate.check(&after) {
        Ok(()) => println!("gate(starter): PASS"),
        Err(v) => {
            println!("gate(starter): BLOCKED {v:?}");
            blocked = true;
        }
    }

    let suite = suite_v2();
    let naive = run_evals("v2@naive-loop", &naive_suite(&suite), &|r| production_registry(r), &Budget::default()).expect("naive v2");
    let planner = run_evals("v2@planner", &suite, &|r| production_registry(r), &Budget::default()).expect("planner v2");
    println!("\nV2 NAIF    {}", naive.summary());
    println!("V2 PLANNER {}", planner.summary());
    for t in naive.tasks.iter().filter(|t| !t.ok) {
        println!("  NAIF FAIL {} — {}", t.id, t.detail);
    }
    let gate2 = Gate { min_pass_rate: 1.0, max_avg_tokens: 100_000.0, max_avg_ms: 100_000.0 };
    match gate2.check(&planner) {
        Ok(()) => println!("gate(v2 planner): PASS"),
        Err(v) => {
            println!("gate(v2 planner): BLOCKED {v:?}");
            blocked = true;
        }
    }
    let regs = regressions_vs(&naive, &planner, 0.0, 10.0);
    if regs.is_empty() {
        println!("regressions naive->planner: none");
    } else {
        for r in &regs {
            println!("regression: {r}");
        }
    }

    if blocked {
        std::process::exit(1);
    }
}
