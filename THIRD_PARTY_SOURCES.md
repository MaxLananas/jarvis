# Third-party sources

Research for Mission Titanesque. Repositories were cloned outside the repo to `/home/user/research`
and their top-level LICENSE files were read. **No code was copied or ported in this change**: the
ideas were reimplemented on top of the existing `rusqlite`/FTS5 stack.

| Project | License (read) | Used for | How |
|---|---|---|---|
| ponytail (DietrichGebert/ponytail) | MIT, © 2026 DietrichGebert | Working method: smallest complete diff, `shortcut:` debt markers | Method only, no code |
| mem0 (mem0ai/mem0) | Apache-2.0 | Memory add/search/dedup ideas | Idea only, clean reimplementation |
| Letta / MemGPT (letta-ai/letta) | Apache-2.0 | Tiered memory (core/archival) idea | Idea only |
| Cognee (topoteretes/cognee) | Apache-2.0 | Graph + vector memory ingestion idea | Idea only |
| GraphRAG (microsoft/graphrag) | MIT, © Microsoft | Community summaries idea (not implemented here) | Idea only |
| Aider (Aider-AI/aider) | Apache-2.0 | Repo-map: rank symbols by reference graph | Idea only |
| GitHub CLI (cli/cli) | MIT, © GitHub | PR/checks lifecycle via `gh` | Idea only; no code |

If a future change ports actual code from any of these, add the file, the upstream commit, and the
license notice here in the same change.

---
# Third-party sources — research for the agent harness

The harness (`crates/harness/`, crate `proxtrace-harness`) was built after a
hands-on reading of the reference harnesses below. Policy applied, per
source: **MIT/Apache-2.0/BSD → port/adapt with attribution; otherwise →
ideas only, clean reimplementation, noted here.** No code was copied blind:
every ported mechanism was re-expressed in this codebase's idioms (sync
core, std-only clock, JSONL journal, millicent accounting) and is covered
by tests written here. File headers in `crates/harness/src/*.rs` repeat the
attribution where a mechanism came from.

Research clones were made outside the repository (not committed).

| Project | License (verified at clone) | What was taken | How |
|---|---|---|---|
| DietrichGebert/ponytail | MIT | The ponytail working discipline (rung ladder, YAGNI, `ponytail:` shortcut comments) | Skill adapted and shipped as `crates/harness/skills/ponytail/SKILL.md`, attribution in-file. Method applied to the whole change. |
| obra/superpowers | MIT | Discipline skills: TDD (RED-GREEN-REFACTOR), systematic debugging, verification-before-completion | Condensed into shipped skills `tdd`, `systematic-debugging`, `verification-before-completion` (own wording, attribution in-file). |
| anthropics/skills | Apache-2.0 (repo notices) | SKILL.md conventions: frontmatter `name`/`description`, progressive disclosure (catalogue → selective load) | Format compatibility in `crates/harness/src/skills.rs` (`description` maps to `when`); catalogue/select split mirrors the desktop loader. |
| NousResearch/hermes-agent | MIT | Ideas: self-improving skill loop, persistent memory lessons feeding the next run | Ideas only. Implemented natively: traced skill invocation + persisted use counters; lesson memory already exists in `crates/jarvis/src/agentloop.rs`/`memory.rs` and was left untouched. |
| All-Hands-AI/OpenHands | MIT | Ideas: event-stream-as-truth architecture, action/observation records | Ideas only. Clean reimplementation as the JSONL `Journal` (`crates/harness/src/journal.rs`) with call/result pairing and replay. |
| princeton-nlp/SWE-agent | MIT | Ideas: agent-computer interface discipline, cost/step budgets, structured-output repair turns | Ideas only. Implemented as budget fields in `planner::Budget` and `provider::complete_json` bounded repair. |
| block/goose | Apache-2.0 | Ideas: extension/tool registry separation, recipes-as-data | Ideas only. Registry in `tools.rs`; plans as data in `planner.rs`. No Goose code ported (its provider/tool stack is async/Tokio-shaped; ours is deliberately sync). |
| paul-gauthier/aider | Apache-2.0 | Ideas: edit-format discipline, repo-map awareness | Ideas only; nothing ported (fs tools cover the need for evals; desktop tools remain authoritative in the app). |
| badlogic/pi-mono (pi coding agent) | MIT | Ideas: minimal core, provider-abstraction minimalism, runtime-behind-traits clock pattern | Ideas only; same pattern as `proxtrace-core::time`, already house style. |
| rig (Rust LLM framework) | MIT/Apache-2.0 | Looked at for provider-trait shape | Not adopted: rig's async/graph machinery is heavier than the sync seam needed here (ponytail rung 2: the desktop `providers.rs` pattern already exists in-repo). |

## Code actually reused inside this repository

- `proxtrace_core::jail::Jail::admit` — lexical folder-line enforcement for
  the harness filesystem tools (`tools.rs::jailed`), plus a canonical-path
  containment re-check. This is intra-repo reuse, not third-party code.
- The desktop registry shape (`crates/jarvis/src/tools.rs`: name /
  description / risk / JSON parameters) and the desktop SKILL.md format
  (`crates/jarvis/src/skills.rs`: title/when/tags/version/uses header) are
  mirrored so harness-produced artifacts remain compatible with the app.

## Explicitly not touched (per mission constraints)

`crates/screen`, `crates/platform`, `desktop/src/views/Cerveau.tsx`,
`desktop/src/components/NightEnginePanel.tsx`, memory/graph/forge modules.
