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

---
# Third-party sources — research for the agent harness

The harness (`crates/harness/`, crate `my-jarvis-harness`) was built after a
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
| badlogic/pi-mono (pi coding agent) | MIT | Ideas: minimal core, provider-abstraction minimalism, runtime-behind-traits clock pattern | Ideas only; same pattern as `my-jarvis-core::time`, already house style. |
| rig (Rust LLM framework) | MIT/Apache-2.0 | Looked at for provider-trait shape | Not adopted: rig's async/graph machinery is heavier than the sync seam needed here (ponytail rung 2: the desktop `providers.rs` pattern already exists in-repo). |

## Code actually reused inside this repository

- `my_jarvis_core::jail::Jail::admit` — lexical folder-line enforcement for
  the harness filesystem tools (`tools.rs::jailed`), plus a canonical-path
  containment re-check. This is intra-repo reuse, not third-party code.
- The desktop registry shape (`crates/jarvis/src/tools.rs`: name /
  description / risk / JSON parameters) and the desktop SKILL.md format
  (`crates/jarvis/src/skills.rs`: title/when/tags/version/uses header) are
  mirrored so harness-produced artifacts remain compatible with the app.

## Explicitly not touched (per mission constraints)

`crates/screen`, `crates/platform`, `desktop/src/views/Cerveau.tsx`,
`desktop/src/components/NightEnginePanel.tsx`, memory/graph/forge modules.
# Sources tierces, licences et attribution (ÉTAPE 1)

Toutes les recherches ont été clonées **hors du dépôt** dans `/home/user/research/libs`. Chaque `LICENSE` a été lue avant toute décision. Aucun code source copié-collé : les idées basse-couche ont été réimplémentées proprement et sobrement dans les zones autorisées (`crates/core`, `crates/server`, `crates/tunnel`, `crates/fleet`), avec la crypto exclusivement déléguée à `ed25519-dalek`, `blake3` et `getrandom` (déjà dans le lock). Les crates vendues dans `/home/user/research/vendor` conservent leurs en-têtes et licences d'origine (MIT / Apache-2.0 / BSD / ISC / Unicode-3.0 / Zlib).

| Source | Licence lue | Idée étudiée | Décision et usage dans JARVIS |
| --- | --- | --- | --- |
| n0-computer/iroh | Apache-2.0, MIT | Identité de nœud, connexions pair-à-pair authentifiées, relay fallback | Idée d'identité stable par clé : `fleet::identity` dérive `NodeId = blake3(public)` ; pas de copie de la pile QUIC |
| libp2p/rust-libp2p | MIT | Protocoles modulaires, arbitrage de transports, découverte | `tunnel::transport::plan` (priorité + repli webhook) et `fleet::discovery` (beacon + manuel), réimplémentés sans stack réseau |
| databendlabs/openraft | Apache-2.0, MIT | Élection et journal répliqué | **Non retenu** : trop lourd pour la flotte cible ; `fleet::lease` utilise un simple bail signé avec termes (limite split-brain documentée) |
| y-crdt/yrs | MIT | CRDT pour état distribué | `fleet::crdt` : LWW-Element-Set signé par nœud pour pointeurs de tâches (hashes uniquement, jamais de secrets en clair) |
| automerge/automerge-rs | MIT | Fusion convergente d'opérations | Propriétés de convergence testées dans `fleet::crdt` (ordre indifférent, idempotence) ; implémentation propre |
| mcginty/snow | Apache-2.0, MIT | Noise Protocol, handshake authentifié | Utilisé comme référence conceptuelle pour la liaison identité↔signature (`fleet::identity::sign_frame`) ; aucun handshake réimplémenté |
| rustls/rustls | Apache-2.0, ISC, MIT | TLS strict, vérification de certificats, refus fail-closed | Inspire le refus fail-closed de l'horloge et du nonce (`core::auth`) ; TLS reste délégué au système/CF tunnel |
| tailscale/tailscale | BSD-3-Clause | Détection de tailnet, nom stable, contrôle d'accès | `tunnel::transport::detect_tailnet` (indices d'environnement + binaire `tailscale`), sans dépendance au daemon |
| headscale | BSD-3-Clause | Serveur de coordination auto-hébergé | Même détection `HEADSCALE_HOST` ; aucune copie de code |
| syncthing/syncthing | MPL-2.0 | File hors-ligne, synchronisation de pairs | **MPL-2.0 : aucun code copié** ; l'idée store-and-forward est réimplémentée proprement dans `fleet::queue` (idempotence par id, refus de secrets) |
| rustsec/rustsec (cargo-audit) | Apache-2.0 OR MIT (déclaré dans les manifests ; pas de LICENSE à la racine) | Base d'avis et audit du lock | Intégré en CI via `cargo audit` (voir `deny.toml` et `.github/workflows/security.yml`) |
| EmbarkStudios/cargo-deny | Apache-2.0, MIT | Politique de licences, bannissements, sources | `deny.toml` + CI `cargo deny check`, `scripts/check-licenses.py` |
| sigstore/cosign | Apache-2.0 | Signature de releases et vérification | Inspire la signature de releases par `minisign` (libre) documentée dans `docs/SUPPLY-CHAIN.md` ; pas de code copié |
| open-telemetry/opentelemetry-rust | Apache-2.0 | Corrélation traces/requêtes, spans | `core::observe` produit des spans JSON compatibles OTLP sans dépendance SDK ; feature d'export optionnelle future |

## Traçabilité des adaptions

- `docs/THREAT-MODEL.md` : menaces et parades, dont les sources ci-dessus éclairent les designs.
- `crates/core/src/injection.rs` : détecteur maison (heuristiques auditable, aucune copie de corpus tiers).
- `crates/fleet/src/discovery.rs` : `ponytail: PX1MDNS1 sur un seul TXT, pas de DNS-SD complet ; à lever si découverte multi-services ou IPv6-only requise`.
- Les clones de recherche restent sous `/home/user/research/libs` et ne sont pas versionnés ; `Cargo.lock` et les crates vendues conservent leurs métadonnées de licence d'origine.
