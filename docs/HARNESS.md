# The agent harness (`proxtrace-harness`)

A pure-sync Rust crate (`crates/harness/`) implementing the runtime an
autonomous JARVIS agent loop needs: unified tools, multi-LLM providers,
planner-executor, skills, parallel sub-agents, offline evals. No platform
code, no new dependencies — serde/serde_json and the `proxtrace-core` jail
are reused. The desktop stack (`crates/jarvis/src/tools.rs`,
`providers.rs`, `subagents.rs`, `teamlab.rs`, `skills.rs`) remains the
production path; this crate is its testable core and the seam future
desktop wiring plugs into.

## Modules

| Module | Role |
|---|---|
| `clock` | `Clock` trait; `SystemClock`, deterministic `FakeClock` |
| `journal` | Append-only JSONL events (call/result pairs), reopenable after a crash |
| `schema` | Tiny JSON-Schema subset validator (type/required/enum/bounds/items) |
| `tools` | Typed registry: validated calls, parallel batches, timeouts, cancel, journaling, `replay()`; 5 jailed fs tools (`fs_list/read/write/search/stat`) |
| `provider` | `LlmProvider` trait (streaming callback), `FakeProvider`, `RetryProvider` (transient-only, recorded sleeps), `complete_json` (bounded repair), `CostLedger` (millicents, persisted), `ModelRouter` (plan/main vs cheap vs verify), `HttpProvider` (`http://` SSE, std::net) |
| `planner` | `Plan`/`Step` as data, `decompose()` via structured output, `Executor`: budgets (steps/tokens/cost/deadline), verification gates, bounded self-correction, `Context` compaction with pinned decisions, persisted `RunState` resume |
| `skills` | SKILL.md discovery (desktop + Anthropic headers), scored `select()`, traced `invoke()` with persisted use count; shipped skills: ponytail, tdd, systematic-debugging, verification-before-completion |
| `team` | `run_team`: scope claims before launch (conflicts named), reservation-based shared budget, per-worker `WorkerReport`, orchestrator merge |
| `evals` | `run_evals` on fake providers + fake clock (exact tokens/ms), `Gate` blocking thresholds, `regressions_vs` baseline comparison, `starter_suite` for before/after |

## Quick tour

```rust
use proxtrace_harness::tools::builtin_registry;
use proxtrace_harness::planner::{decompose, Executor, Budget};
use proxtrace_harness::provider::{ModelRouter};
// 1. decompose a goal into verified steps (model at the Plan tier,
//    structured output with bounded repair) — or build a Plan by hand.
// 2. executor.run(&plan, run_id, &Budget::default(), &cancel, None, &root)
//    -> RunReport { ok, steps, tokens_used, cost_millicents, ms }
// Every tool call and verification lands in the Journal; replay() can
// re-execute a recorded session against a fresh registry.
```

## Try the numbers

```
cargo run -p proxtrace-harness --example eval_demo
cargo test -p proxtrace-harness
```

The demo runs the same suite fragile (1 attempt) vs harness-default
(3 attempts + verification): deterministic before/after pass rate,
tokens/task, ms/task.

## Known ceilings (ponytail comments in code say the same, per site)

- `HttpProvider` is `http://`-only (localhost runtimes); HTTPS belongs to
  the desktop reqwest stack behind the same trait.
- Tool timeouts detach the worker thread (Rust cannot kill threads);
  built-in tools are short fs ops and check the cancel flag.
- Schema validator: subset only; `$ref` is refused, not half-supported.
- Compaction summarizer is deterministic truncation by default; swap in a
  model-backed summarizer behind the same `Fn(&[String]) -> String` seam.
- Team cost is accounted via the shared `CostLedger`; token reservation
  uses estimates (prompt estimate + 512 output) settled with real usage.
