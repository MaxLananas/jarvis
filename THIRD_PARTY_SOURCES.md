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
