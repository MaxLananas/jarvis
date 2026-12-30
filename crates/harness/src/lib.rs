//! # my-jarvis-harness — autonomous agent harness core
//!
//! The runtime JARVIS's agent loop needs, as a pure synchronous crate with
//! no platform code and no new dependencies (serde/serde_json plus the
//! existing `my-jarvis-core` jail are reused):
//!
//! - [`tools`] — unified tool registry: JSON-schema-validated calls,
//!   parallel batches, timeouts/cancellation, journaled in/out, replay of
//!   a recorded session; five built-in jailed filesystem tools.
//! - [`provider`] — provider seam (`LlmProvider`) with streaming, bounded
//!   repair structured output, retry/backoff on transient errors only,
//!   per-run token/cost accounting persisted to disk, model routing by
//!   task kind, a scripted `FakeProvider` for evals, and an `http://`
//!   streaming client for localhost OpenAI-compatible servers.
//! - [`planner`] — planner-executor: model decomposition into verified
//!   steps, step/token/cost/deadline budgets, verification gates with
//!   bounded self-correction, context compaction that pins decisions, and
//!   crash resume from persisted run state.
//! - [`skills`] — SKILL.md discovery (desktop-compatible format),
//!   token-scored selective loading, traced invocation; four skills ship
//!   in `crates/harness/skills/`.
//! - [`team`] — parallel sub-agents: exclusive file-scope claims made
//!   before any worker starts, reservation-enforced team budget
//!   (tokens/cost/deadline), structured per-worker reports merged by the
//!   orchestrator.
//! - [`evals`] — offline benchmarks on fake providers and a fake clock:
//!   reproducible success rate, tokens/task and ms/task, with a blocking
//!   gate and baseline regression comparison.
#![forbid(unsafe_code)]

pub mod clock;
pub mod codetools;
pub mod context;
pub mod evals;
pub mod journal;
pub mod mcp;
pub mod planner;
pub mod provider;
pub mod real;
pub mod schema;
pub mod secrets;
pub mod shelltool;
pub mod skills;
pub mod store;
pub mod team;
pub mod team2;
pub mod tools;
pub mod web;
