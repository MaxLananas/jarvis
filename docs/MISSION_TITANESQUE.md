# Mission Titanesque: status and skills

## Skills adopted (Step 0)

1. **ponytail** (MIT): read `skills/ponytail/SKILL.md` before writing. Applied: reuse `rusqlite` and existing
   FTS5 memory instead of a new search engine; smallest complete diff; `shortcut:` markers for known limits.
2. **Vector DB / embeddings**: existing `memory.rs` uses 384-d feature-hash embeddings with `cosine_i8`. No
   new vector store added (a trait + local model is still to do).
3. **Code graphs**: existing `graph.rs` (bi-temporal entity/relation edges). Repo symbol graph not yet built.
4. **GitHub API / PR lifecycle**: existing `forge.rs` (PRs, checks via local CI, merge queue, reviews).
   `gh` is authenticated in the sandbox; no new GitHub integration in this change.
5. **Scheduling / jobs**: existing `nightengine.rs` (durable `night_queue`, crash recovery, quotas).

## Audit (Step 2), honest inventory

Baseline on Linux (GitHub runner, `cargo test -p proxtrace-jarvis --lib --locked`, this branch):
**288 passed, 3 failed, 3 ignored**. The 3 failures are pre-existing and environment-dependent, not touched here:

- `tests::the_workspace_line_refuses_escapes`: uses Windows-style `C:/...` paths; not an escape on Linux.
- `telegram::tests::pairing_needs_a_token_and_returns_six_digits`: Windows-oriented setup.
- `forge::tests::bisect_finds_first_bad_commit`: depends on `python` and git identity on the runner.

Works: 5-layer memory with FTS5 + trigram + hashed vectors, dedup, metrics; night queue with recovery,
quotas, verification gate; forge PR/merge/queue; bi-temporal graph.

Holes found:
- **Sacred-rule violation (fixed here):** `consolidate_memory` closed graph edges directly
  (`UPDATE graph_relations SET invalid_at`) with no human validation.
- Duplicate memories are only counted, not surfaced for review.
- The memory layers are not episodic/semantic/procedural as the mission asks (they are `working/fact/note/lesson/procedure`).
- No repo symbol graph, no document/web ingestion with robots.txt, no signed webhooks with replay protection.
- Night Engine has no kill-switch test beyond what already exists; no per-job priorities or fair-share budgets.
- Desktop has no UI for proposals yet.

## Tranche delivered in this change

### d) Dream proposals: human review, never auto-applied

- New additive table `dream_proposals(id, kind, target, payload, status, created_at, decided_at, UNIQUE(kind,target))`.
  Created by `ensure_schema`. Rollback: `DROP TABLE dream_proposals` (no other table is altered).
- `propose_graph_contradictions` writes proposals only; `graph_relations` is not touched.
- `decide_dream_proposal(id, approve)` is the only path that changes graph state; one decision per proposal;
  every decision is written to the activity log.
- Tauri commands: `night_proposals`, `night_proposal_decide`. Frontend API entries added in `desktop/src/lib/api.ts`.
- Tests: `graph_contradiction_closes_old_edge_not_delete` (propose ≠ apply, approve applies),
  `contradictions_resolve_bulk_disjoint_and_star_graphs` (1770 proposals from a 60-edge star, dedup on rerun,
  decided once), `dream_proposal_rejection_never_touches_graph`.

## Migrations

| Migration | Type | Rollback |
|---|---|---|
| `dream_proposals` table + `dream_proposals_status` index (in `nightengine::ensure_schema`) | additive | `DROP INDEX dream_proposals_status; DROP TABLE dream_proposals;` |

## Not done (explicit)

Tranches a, b, c, e, f, g, h of the mission are **not** delivered in this change. Each needs its own
tested PR; the order and scope above is the plan. The mission's full scope was not achievable in one
session without breaking the green-tests-per-tranche rule.

## Verification

- Rust toolchain is not installed in the sandbox and `static.rust-lang.org` is unreachable. Compilation and tests ran on
  GitHub Actions (`verify-titanesque`, Ubuntu, with Tauri system deps and `desktop` built first).
- Result on the final commit: 288 passed, 3 failed (the 3 pre-existing failures above). The new tests pass.
- Not verified: `RUSTFLAGS=-D warnings` build of the whole workspace and the desktop TypeScript build for the new API entries. Run `ci` on the PR before merging.
