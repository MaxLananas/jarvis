# Third-Party Sources & Attributions

This document lists open-source projects studied during the design and implementation of JARVIS Computer Use (`crates/platform/src/computer_use.rs`, `crates/server/src/desktop.rs`, and `desktop/src/views/ComputerUse.tsx`).

All code in this repository is original Rust/TypeScript implementation; no source files were copied verbatim. Ideas, architectural patterns, and protocol conventions were adapted under the terms of their respective licenses:

| Project | Repository | License | Concepts Adapted |
|---|---|---|---|
| **Microsoft UFO** | `https://github.com/microsoft/UFO` | MIT | Multi-layer Windows UIA + visual perception fusion, compact LLM-consumable semantic control tree, application-specific UIA grounding. |
| **browser-use** | `https://github.com/browser-use/browser-use` | MIT | Chromium DevTools Protocol (CDP) tab/DOM abstraction and multi-step form automation patterns. |
| **Agent-S** | `https://github.com/simular-ai/Agent-S` | Apache-2.0 | Hierarchical perception-action loop, trajectory recording/replay, and grounding separation (semantic UIA vs pixel coordinates). |
| **OSWorld** | `https://github.com/xlang-ai/OSWorld` | Apache-2.0 | Simulated OS task evaluation harness, deterministic environment reset/replay, and per-turn latency & grounding accuracy metrics. |

---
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
