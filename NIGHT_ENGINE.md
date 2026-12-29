# Night Engineering Engine — `crates/jarvis/src/nightengine.rs`

Autonomous, persistent self-improvement that runs while the owner is away:
examines Jarvis' own code, hunts bugs, researches, proposes changes,
cross-critiques them with independent models, verifies them in isolation,
and **never merges anything into stable without the owner's explicit validation**.

## The loop (one cycle = one job, then it finds the next)
1. **Recover** — `running`/`interrupted` jobs return to `queued` (attempts+1): a restart
   looks exactly like a normal continuation (Temporal-style durable state in SQLite).
2. **Primary work** — a role-specialised model (architect / implementer / researcher…)
   answers via the live preset table in `providers.rs` (`complete_once_with_target`).
   `LiveModel` walks the role's whole candidate list until a provider actually answers:
   a dead local bridge, a 429 or an empty reply never abort a cycle; each try updates
   the per-provider quota/cooldown in `night_quota`.
3. **Cross-critique** — an independent critic on a **different** provider (forced exclusion)
   must ACCEPT or REJECT; disagreement is detected (REJECT/REJET keywords or low token overlap).
4. **Orchestration** — the 7-axis self-critique decision (why / really solved / better
   architecture / new-bug risk / test coverage / model agreement / perf) is journalled
   in `night_decisions`.
5. **Verification gate** — protected-file policy check; when `proxtrace.repo` is set, the
   proposal is recorded as `PROPOSED.patch` in its own git worktree (`night/<id>` branch)
   and `cargo check` runs there (via vcvars64 on Windows). Verification problems requeue
   the job (bounded attempts), then open a `find_bug` investigation — the engine never
   stops: `enqueue_next_exploration` always seeds the next dimension
   (performance / security / quality / architecture / research / refactor).

## Provider routing — measured on the owner's machine (live probe, 2026-12-29, no key)
- Answered OK: `vireonix`, `apisfreellm`, `kilo`, `aihorde`, `vexa`
- 429 free-tier rate limits: `blockrun`, `ovh` (handled by quota cooldown + fallthrough)
- 403 Cloudflare wall: `grexlabs` (dropped from routing)
- Unreachable: `gcf` (local bridge `http://localhost:8787/v1`, usually down → last resort only)
- `groq` (gpt-oss-120b) first when a key is configured; never called without one.

## Memory consolidation (dreaming pass)
- Graph contradictions close the old edge (`invalid_at` stamped), never delete (Graphiti;
  retirement scoped to replaceable edges — the #1728 fix, unrelated facts untouched).
- Duplicate memories are counted/reported, never removed.
- Repeated tool traces can be distilled into owner-gated skill proposals (`night_skillscan`,
  Hermes-style; auto-write only when `night_engine.auto_skill=on`).

## Safety invariants
- Experiments isolated in worktrees; `integrate` only flips status for owner validation —
  the engine **never writes stable source itself**.
- `PROTECTED` guard rejects proposals touching secret/protection paths.
- Free/keyless providers first; no spend without a configured key; quotas respected.
- UI: Cerveau → « Atelier de nuit » panel (start/stop, run cycle, seed, consolidate,
  validated proposals with patch preview + integrate button, queue, decisions).

## State
Settings (kv): `night_engine.enabled`, `night_engine.explore_idx`, `night_engine.auto_skill`.
Tables: `night_queue`, `night_decisions`, `night_cycles`, `night_quota`, `night_skill_traces`.
On startup, `lib.rs::run()` calls `ensure_running` — the engine resumes itself iff enabled.

## Verification status (2026-12-29, real machine via px1 host/exec)
- `cargo check -p proxtrace-jarvis`: rc=0. `cargo check --workspace`: rc=0 (11.25 s).
- `cargo test -p proxtrace-jarvis --lib nightengine`: **12/12 passed** (incl. regression tests
  for the model-failure path and provider-column persistence).
- `cargo test -p proxtrace-jarvis --lib`: **151 passed, 0 failed**, 3 ignored (live probes).
- Frontend `npm run typecheck`: rc=0; `npm run build`: rc=0 (dist regenerated).
- Live provider probe (all presets, tiny prompt): see routing section above.
- Live night cycle (`examples/night_live_probe.rs`, temp DB): primary=`kilo`,
  critic=`vireonix` (different provider), disagreement detected, status
  `validated_awaiting_approval`, next exploration auto-enqueued. Probe kept for manual reuse.
- Bugs fixed by the test campaign: `save_quota` Result type, test double-`Arc`,
  `Job::from_row` column off-by-one (every re-read job crashed), lazy `graph_relations`
  creation, duplicate `nightEnqueue` name in `api.ts` (renamed `nightEnqueueV2`),
  single-fallback → full candidate walk in `LiveModel`.
- Full binary built 2026-12-28 21:41 (`cargo build --target-dir target-night`, rc=0, 3m11s)
  and copied to a distinct name so the running instance is never disturbed:
  `Jarvis-Nuit.exe` (32,510,464 bytes, SHA256
  `8221a37edad7db18591eeaac992959c8653560723b9e57846fa687d3c6227db2`) at the repo root
  and on the Desktop. The px1 tunnel is hosted by Jarvis itself: **never kill the running
  app to link a build** — use `--target-dir` or close it manually first.

## Remaining wiring (known)
- Call `record_trace` from the tool-execution loop to feed procedural-learning detection
  (the scan/report side is complete and gated).
- PowerLab still shows the legacy `nightworker` stub panel; merge it onto this engine later.
