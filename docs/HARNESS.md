# The agent harness (`proxtrace-harness`)

A pure-sync Rust crate (`crates/harness/`) implementing the runtime an
autonomous JARVIS agent loop needs: unified tools, multi-LLM providers,
planner-executor, skills, parallel sub-agents, offline evals. No platform
code and no new crates.io entries — serde/serde_json, reqwest and
rusqlite were already locked for the desktop app, and the
`proxtrace-core` jail is reused. The desktop stack (`crates/jarvis/src/tools.rs`,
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

- `HttpProvider` (std::net) stays `http://`-only for loopback tests;
  real traffic goes through `real.rs` (reqwest + rustls) behind the same
  trait — see Round 2 below. Superseded, kept for tests.
- Tool timeouts detach the worker thread (Rust cannot kill threads);
  built-in tools are short fs ops and check the cancel flag.
- Schema validator: subset only; `$ref` is refused, not half-supported.
- Compaction summarizer is deterministic truncation by default; swap in a
  model-backed summarizer behind the same `Fn(&[String]) -> String` seam.
- Team cost is accounted via the shared `CostLedger`; token reservation
  uses estimates (prompt estimate + 512 output) settled with real usage.

## Round 2: real providers, durable execution, production tools, desktop UI

The harness is now wired into the desktop app, with a dedicated CI job
(`.github/workflows/harness.yml`: warning-free build, full test suite,
blocking eval gate — the main `ci.yml` linux job remains red on
`main` for unrelated glib reasons).

**Providers (`real.rs`)** — HTTPS via the already-locked reqwest
(rustls): Anthropic Messages API (SSE streaming, native `tool_use`,
vision content blocks, `cache_control` prompt caching) and any
OpenAI-compatible endpoint (incl. local routers such as a FreeLLMAPI on
`localhost:3001`; the configured model name/variant alias passes
through verbatim — nothing is hardcoded). Structured output is native
on both dialects, with bounded repair kept as fallback. SSE parsers are
tolerant (junk lines skipped, typed `ProviderError`, never a panic);
keys travel only in headers as `Secret`s. Smoke tests against the live
APIs exist as `#[ignore]` tests in `crates/harness/tests/smoke.rs`,
gated on env vars, listed in the PR — they do not run without keys.

**Durable execution (`store.rs`)** — the run/step/tool-call state
machine persists in additive `harness_*` tables in the app's SQLite
(the app schema is untouched). A killed process resumes from the last
checkpoint: per-tool-call idempotency keys mean a completed side
effect is replayed from the store, never duplicated (proven by a test
that panics a thread mid-step). Leases/heartbeats guard steps;
budgets (steps, tokens, cost, deadline) survive the restart; journal
events are mirrored (secret-scrubbed) into `harness_events` for
UI/replay. Cancellation propagates to tools and providers.

**Production tools (`codetools.rs`, `shelltool.rs`, `web.rs`, `mcp.rs`)**
— `code_grep` (file:line), ranked `repo_map`, surgical `apply_patch`
(exact context, atomic refusal), `git_status`/`git_diff`, bounded
`test_run`; subprocesses run with a real deadline + kill. Shell is
tiered: read-only inspection runs freely, everything else needs a
one-sentence `explain` plus the owner's approval through the app's
existing AskDesk flow (refusal = typed `APPROVAL_DENIED`).
`web_fetch` is byte-capped on the wire with a small HTML→text
extractor. MCP is a hand-rolled JSON-RPC stdio client on serde_json
(`initialize`/`tools/list`/`tools/call`, per-request timeouts, servers
declared in config), proven against a fake MCP server built in the
test suite (`src/bin/fake_mcp_server.rs`).

**Team v2 (`team2.rs`)** — one git worktree per worker, write scopes
enforced *in the tool layer* (not the prompt), patch collection
(including untracked files), a review gate that applies each patch to
a scratch worktree and runs the test command there — passing patches
are *proposed* for merge, never auto-merged. A structured blackboard
(decisions/facts/blockers) is read by workers and journaled.

**Context v2 (`context.rs`)** — ranked, bounded repo-map; tool-output
compression (line dedup, JSON minification, counted truncation
markers); a `MemoryHook` trait decoupling app memory (recall at run
start, episodic summarization during compaction — an in-memory fake
ships for tests); stable-prefix prompt assembly with an observable
hash so provider prompt caching can hit.

**Evals v2 (`evals.rs`)** — 35 deterministic offline tasks (fs, patches,
grep, chains, model correction, sanitized HTTP-cassette replay, git
fixtures, scope/jail refusals, budget/deadline honest failures) run
two ways on the same suite: naive loop (1 attempt, no verification)
vs planner. The CI eval gate runs `eval_demo` and blocks (exit 1) on
any planner failure or regression.

**Desktop UI** — `AgentRuns` view (NAV: "Agent Runs"): start runs
against the configured provider/workspace, watch steps/journal live,
cancel, and resume crashed runs. Commands:
`harness_start_run/cancel_run/resume_run/list_runs/run_detail`;
approvals reuse the existing AskDesk UI. Optional settings:
`harness.mcp` (JSON array of MCP server configs), `harness.prices`
(JSON price table).

**Security posture** — secrets are scrubbed before journaling,
store-mirroring, hooks and exports (tested end-to-end); typed errors
everywhere; timeouts on provider/tool/MCP/web/subprocess paths;
zero non-test `unwrap()` in the round-2 modules (grep-proven in the PR).
