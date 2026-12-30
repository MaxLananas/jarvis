# Carte au trésor — fouille du 2026-12-30

**Question directrice** : *qu'est-ce qui, importé ou détourné dans JARVIS, le rend
immense — et/ou rapporte de l'argent ?*

Réponse en une ligne : **JARVIS ne doit pas gagner le concours du meilleur agent
GUI (les benchmarks montrent que personne ne le gagne) ; il doit devenir le seul
agent desktop dont chaque acte est prouvé, portable et vérifiable hors ligne,
alimenté par de l'inférence quasi gratuite et gouverné par des skills maîtrisés.**
Tout le reste de cette carte découle de cette phrase.

- → Page finale obligatoire : **[Les 10 trouvailles qui changent tout](10-TROUVAILLES.md)**
- → Plan : **[docs/roadmap/PLAN-72H.md](../roadmap/PLAN-72H.md)**
- → Écosystème des agents (synthèse sourcée du 2026-12-30) : **[ECOSYSTEM-2026-12.md](ECOSYSTEM-2026-12.md)**
- → Argent : **[ARGENT.md](ARGENT.md)**
- → Skills adoptés : **[SKILLS.md](SKILLS.md)**
- → Journal daté des requêtes / filtres / exclusions : **[JOURNAL.md](JOURNAL.md)**
- → Preuves exécutées : **[spikes/README.md](../../spikes/README.md)**

---

## Couche 1 — Ce qui change tout (déjà prouvé par exécution)

| # | Trésor | Détournement | Preuve | Verdict |
|---|---|---|---|---|
| 1 | Word record signé px1 (`AGENTS.md`, `docs/TOOLS.md`, 2026-12-30) + EU AI Act art. 12/19/26 ([gravity.fast](https://gravity.fast/blog/ai-agent-audit-trails/), 2026-10-26) | Chaîne SHA-256 + signature Ed25519/entrée + ancre Merkle quotidienne signée, inspiration [`auditmcp`](https://github.com/Ahlyx/auditmcp), [`akmon`](https://github.com/radotsvetkov/akmon), [`agent-audit-anchor`](https://github.com/aamacmillan/agent-audit-anchor) | `spikes/px1_attestation` : 0,14 ms/vérif, ancre 1,02 ms, falsification détectée | **ADOPTER + DÉTOURNER** |
| 2 | `sqlite-vec` v0.1.9 ([NiharDaily](https://nihardaily.com/posts/vector-search-benchmark-9-setups-006-ms-to-55-ms), 2026-12-24) | Mémoire sémantique dans le fichier SQLite existant, atomique avec l'audit | `spikes/local_semantic_memory` : 50k×384, p50 47,44 ms, rappel 1,0000 | **ADOPTER** |
| 3 | CaMeL / AgentDojo ([HoneyHive](https://www.honeyhive.ai/learn/agentdojo), 2026-12-15) + canaris MCP ([`mcp-canary`](https://github.com/nirbhontop/mcp-canary), 2026-12-21) | Souillure de provenance sur les arguments *avant* l'approbation px1 | `spikes/provenance_firewall` : 14/14 vs 10/14 mots-clés, 0,005 ms | **DÉTOURNER** |
| 4 | 61 API gratuites ([`awesome-free-llm-apis`](https://github.com/amardeeplakshkar/awesome-free-llm-apis), 2026-12-26) + AI Horde ([`AI-Horde`](https://github.com/Haidra-Org/AI-Horde), 2026-05-19) | Routeur à bascule + **barrière de confidentialité** + repli local, chaque essai audité | `spikes/free_provider_failover` : 60/60, 0 fuite (mock local ; live à sonder) | **DÉTOURNER** |
| 5 | `ponytail` MIT ([repo](https://github.com/DietrichGebert/ponytail), 2026-12-15 ; [SKILL.md](https://raw.githubusercontent.com/DietrichGebert/ponytail/main/skills/ponytail/SKILL.md)) + `SkillLearnBench` ([COLM'26](https://www.opentrain.ai/papers/skilllearnbench-benchmarking-continual-learning-methods-for-agent-skill-generati--arxiv-2604.20087/), 2026-04-22) | Skill d'écriture + jauge d'import + boucle nocturne à feedback *externe* | `spikes/skill_audit` : 100/100 vs 30/100 | **ADOPTER** |

---

## Couche 2 — Leviers structurels (à prototyper dans les 72 h)

### 2.1 Interopérabilité : ACP, MCP, ODR

- **ACP (Apache-2.0)** : SDK Rust/TS 1.0 (2026-06-25), 42 agents / 19 IDE en
  octobre 2026, v2 Preview (2026-11-20)
  ([classicdba](https://classicdba.com/generative-ai/agent-client-protocol-in-october-2026-what-acp-stabilized-what-v2-draft-adds-and-how-it-differs-from-mcp), 2026-10-21 ;
  [StepTo](https://stepto.net/blog/agent-client-protocol-bring-your-own-agent-ide-2026), 2026-11-03).
  *Retournement* : JARVIS client ACP = il fait tourner Claude Code, Codex,
  Gemini CLI, OpenCode **sous px1** et un seul word record. Voir aussi
  `AGENTS.md` / `SKILL.md` comme « contrat portable entre agents »
  ([issoh.co.jp (JP)](https://www.issoh.co.jp/tech/details/17685/), 2026-10-30).
- **`punkpeye/mcp-proxy`** (révision 2026-07-28, `--tunnel`, `--apiKey`, `--stateless`)
  et **`sparfenyuk/mcp-proxy`** (2,9k ★, 2026-11-08) : brancher n'importe quel
  serveur stdio sans toucher `crates/`.
  ([punkpeye](https://github.com/punkpeye/mcp-proxy), 2026-12-30 ;
  [sparfenyuk](https://github.com/sparfenyuk/mcp-proxy), 2026-11-08)
- **FastMCP *code mode*** : 1 000 outils → 2 outils, jusqu'à −99 % de tokens
  ([apigene](https://apigene.ai/blog/fastmcp), 2026-04-12). À rapprocher de
  `CATALOGUE_MAX = 40` dans `crates/jarvis/src/skills.rs` (2026-12-30).
- **Windows ODR (`odr.exe`) + Agent ID + MCP Firewall** : registre natif des
  connecteurs MCP, identité d'agent distincte
  ([Windows Developer Blog](https://blogs.windows.com/windowsdeveloper/2025/11/18/ignite-2025-furthering-windows-as-the-premier-platform-for-developers-governed-by-security/), 2025-11-18 ;
  [IT-Connect (FR)](https://www.it-connect.tech/microsoft-ignite-2026-ai-agents-are-coming-to-windows-pcs/), 2026-12-08).

### 2.2 Les briques Windows volées aux inconnus (zéro réinvention)

- **OCR hors ligne WinRT** : `Windows.Media.Ocr`, PowerShell **5.1**, 0,54 s
  médiane / 0,70 s p90, 100 % anglais net ≥16 px, 0 % à 12 px, cold call 3 353 ms
  ([`Cray5TP/win-ocr-local`](https://github.com/Cray5TP/win-ocr-local), 2026-12-30 ;
  [openclaw/skills/win-ocr](https://playbooks.com/skills/openclaw/skills/win-ocr), 2026-02-27 ;
  [`niway-dev/kaipu-record#587`](https://github.com/niway-dev/kaipu-record/pull/587)).
- **Capture & input Rust** : `xcap` DXGI/WGC/HDR (nov. 2026),
  [`ml-rust/axp-cu#3`](https://github.com/ml-rust/axp-cu/pull/3) `RawFrame` +
  `LumaGrid 256×160` + plugin CDP avec garde SSRF (2026-12-15),
  `enigo` (~1,8k ★, UIPI à surveiller :
  [`domdomegg/computer-use-mcp#115`](https://github.com/domdomegg/computer-use-mcp/issues/115), 2026-12-01 ;
  [`AoE4-Agent#2`](https://github.com/AoE4-Agent/AoE4-Agent/issues/2), 2026-11-06).
- **Contrôle MCP desktop prêt à lire** : [`zavora-ai/computer-use-mcp`](https://github.com/zavora-ai/computer-use-mcp)
  (MIT, Rust NAPI in-process Windows/macOS, 102 ★), [`mrpulor-gh/nuphus-mcp`](https://github.com/mrpulor-gh/nuphus-mcp)
  (MIT, 338 ★), [`fursonek/wingmode`](https://github.com/fursonek/wingmode)
  (Apache-2.0, voix+vision Windows, 87 ★), [`trrrrrryg/muse-computeruse`](https://github.com/trrrrrryg/muse-computeruse)
  (MIT, FlaUI-MCP + UIA semantic pruning, 65 ★), [`agent-sh/computer-use-linux`](https://github.com/agent-sh/computer-use-linux)
  (MIT, AT-SPI, 1 181 ★, référence d'arbre sémantique).
- **Tunnel** : `cloudflared --allowed-mail` (OTP email, v2026.9.2, 2026-10-02),
  limites 200 requêtes en vol / pas de SSE / pas de SLA
  ([Pinggy](https://pinggy.io/blog/best_cloudflare_tunnel_alternatives/), 2026-11-18) ;
  repli `frp` / `rathole` (Apache-2.0) / Pinggy $2,50/mois.

### 2.3 Le champ de bataille (pour ne pas se tromper de combat)

| Benchmark / produit | Chiffre daté | Ce que ça dit à JARVIS |
|---|---|---|
| Windows Agent Arena ([arXiv:2409.08264](https://hypepaper.app/papers/1ceaab05-3db7-45fc-8d7a-14f744518958), 2024-09-12) | 154 tâches, meilleur 19,5 % vs 74,5 % humain | Le GUI généraliste n'est pas un produit vendable seul |
| WindowsWorld ([ACL 2026](https://aclanthology.org/2026.findings-acl.750.pdf), 2026-07) | 181 tâches, 17 apps, 78 % multi-app, **<21 %** pour tous les agents | Même constat ; la valeur est dans la *preuve* et le *périmètre* |
| OSWorld-Verified / 2.0 ([dev.to](https://dev.to/shubhampalriwala/how-to-evaluate-computer-use-agents-osworld-sandboxed-vms-final-state-grading-and-safety-tests-1f3f), 2026-12-02) | 8 meilleurs à 80,7–90,2 % mais dénominateurs/budgets de pas variables | Ne jamais citer un score de leaderboard sans protocole ; construire sa propre jauge |
| `aulite-ai/aulite` ([GitHub](https://github.com/aulite-ai/aulite), 2026-12-30) | Apache-2.0, proxy LLM local, **146 règles EU AI Act/GDPR**, 8 Annexe III, 251 ★ | Le créneau « conformité agent » est déjà occupé côté *proxy LLM* ; JARVIS occupe le côté *acte sur poste* (plus difficile à copier) |
| `MetapriseAI/OrgKernel` ([GitHub](https://github.com/MetapriseAI/OrgKernel), 2026-07-06) | Apache-2.0, 2 601 ★, Ed25519 + hash-chain + SSO/SCIM | Concurrent crédible sur l'identité d'agent ; différenciation = preuve **locale hors ligne + zéro serveur** |
| Microsoft MXC / Agent 365 ([IT-Connect](https://www.it-connect.tech/microsoft-ignite-2026-ai-agents-are-coming-to-windows-pcs/), 2026-12-08) | $15/user/mois, Intune/Defender/Purview, Windows 365 for Agents $0,40/h | Risque d'absorption ; se positionner comme **attestation portable + indépendance fournisseur** |

---

## Couche 3 — Trésors obscurs, outils détournés et veille

- **`Skill Creator`** (`anthropics/skills`, Apache-2.0) : génère un `SKILL.md`,
  crée des tests, **exécute avec et sans skill et mesure le delta**
  ([Firecrawl](https://www.firecrawl.dev/blog/best-claude-code-skills), 2026-12-14).
  À intégrer dans le moteur nocturne pour ne plus jamais ajouter de skill non mesuré.
- **`firecrawl-developer-index`** (évaluation sans clé) : cherche directement
  dans les **issues, PR et README** au lieu des tutoriels SEO
  ([Firecrawl](https://www.firecrawl.dev/blog/best-claude-code-skills), 2026-12-14)
  → atelier de fouille pour les futures missions de recherche.
- **`markdownregistry.com/kind/skill`** (2026-09-27) : 42 581 skills indexés
  par hash de contenu, **93,2 % notés A**, 19,4 % modifiés en 14 jours
  ([markdownregistry](https://markdownregistry.com/kind/skill)) → source d'import
  filtrée par `spikes/skill_audit/spike.py`.
- **`TheGoat395/Agent-Skills`** (MIT, 80 skills, benchmark public à vérifications
  cachées : 75–82,7 % sans → 93–99,7 % avec ;
  [GitHub](https://github.com/TheGoat395/Agent-Skills), 2026-12-05) et
  **`arXiv:2606.17819`** (500 skills / 1 000 tâches, +5,5 à +22 pts,
  [arxiv](https://arxiv.org/html/2606.17819v1), 2026-06-16).
- **`NVIDIA/SkillSpector`** (31 167 ★ Apache-2.0, scanner de skills avant
  install), **`skillshield-hq/skillshield`** (MIT), **`vaultmcp/vault`** (MIT,
  proxy de scan des réponses MCP), **`ppradyoth/prompt-injection-ctf`** (MIT,
  **65 labs navigateur sans inscription**, OWASP LLM/Agentic Top 10)
  ([GitHub API](https://api.github.com/search/repositories?q=%22_canary%22+OR+%22canarytoken%22+%22mcp%22+prompt+injection), 2026-12-30).
- **`sandbaseai/cli`** (185 ★ Apache-2.0, MCP local, **8 500+ modèles/APIs**,
  comparateur de prix et suivi de runs ; [GitHub](https://github.com/sandbaseai/cli), 2026-12-30)
  → détournement : veille tarifaire automatique du `free_apis.rs`.
- **`miteshpant/trickDrill`** (1 ★, 2026-12-30) : plante de faux secrets sur le
  poste pour mesurer **quel agent les exfiltre** → test de non-fuite pour JARVIS.
- **`LeeYudok/agents-scaffold`** (MIT, 42 ★, **git pre-commit gate** + 13
  presets, [GitHub](https://github.com/LeeYudok/agents-scaffold), 2026-12-28) :
  porter l'idée du hook déterministe avant toute modification de `crates/`.
- **`wuyoscar/AISafetyHot`** (2 043 ★, flux quotidien incidents/papers + MCP,
  [GitHub](https://github.com/wuyoscar/AISafetyHot), 2026-12-30) et
  **`mcp-hn`** (`uvx mcp-hn`, sans clé, [Hermes](https://hermes-agent.ai/mcp-servers/hackernews), 2026-12-07) :
  veille continue « nouveaux trous / nouveaux fournisseurs gratuits ».
- **`aulite` / `trailkit` / `phi-guard` / `OrgKernel` / `akmon` / `auditkit`** :
  patronage open source pour ne pas réécrire le vérificateur d'audit
  (détails dans [JOURNAL.md](JOURNAL.md) §2.2).
- **Leçon de sécurité du terrain** : Microsoft a dû écrire **30 skills** et
  imposer la revue humaine sur sa réécriture Photos (1 021 commits / 5 semaines)
  ([Tech Insights Week 53](https://www.techbyjohan.com/tech-insights-2026-week-53/), 2026-12-28) ;
  la brèche **Mistral Vibe** (sandboxs compromis, secrets à rotater,
  [SecurityWeek](https://www.securityweek.com/mistral-ai-discloses-security-breach-affecting-vibe-users/), 2026-12-28)
  et l'attaque par agent sur Vimm's Lair
  ([Kotaku](https://kotaku.com/29-year-old-video-game-rom-site-gets-taken-offline-by-ai-malware-attack-2001012935), 2026-12-23)
  sont le meilleur argument commercial de JARVIS : **l'agent qui prouve ce qu'il
  n'a pas fait**.

---

## Couche 4 — Rumeurs, pièges et écartés (honnêteté obligatoire)

| Élément | Statut | Cause |
|---|---|---|
| Joignabilité / débits réels d'AI Horde, Kilo `:free`, OVHcloud anonyme, `aichat.fyi`, Pollinations depuis le poste Windows | **Rumeur → à sonder** | Egress sandbox bloqué ; seul le routeur (mock local) est prouvé |
| GA de MXC sur Windows 11 24H2 « octobre 2026 » vs « fin 2026 » | **À vérifier sur poste** | Sources FR divergentes ([Genee](https://www.genee.tech/blog/microsoft-build-2026-mxc-agents-windows-entreprise), 2026-06-04 vs [IT-Connect](https://www.it-connect.tech/microsoft-ignite-2026-ai-agents-are-coming-to-windows-pcs/), 2026-12-08) |
| Projections « marché computer-use 2035 » (Dataintelo, 2026-12-12) | **Écarté (marketing)** | Prévision non vérifiable, aucun usage produit |
| `loomhand/shuttle`, `hicancan/local-runtime-mcp`, `Tcotl/AgentCapture` | **Écartés pour copie** | Licence **AGPL-3.0** incompatible avec MIT/Apache-2.0 du projet ; lecture d'architecture autorisée |
| `nut.js` / fork | **Écarté** | Dérive de licence, surface trop large : `xcap` + `enigo` suffisent |
| Dépôts 0–1 ★ sans release (`QuantumGuard`, `veilpiercer-ledger`, `openID`) | **Rumeur** | Aucun build, aucun test, pas de pérennité |
| Ancien tier OAuth gratuit Qwen | **Écarté** | Discontinué le 2026-04-15 ([Puter tutorials](https://developer.puter.com/tutorials/qwen-api-pricing/), 2026-12-14) |
| `zed-industries/codex-acp` | **Écarté** | Archivé le 2026-07-22 → `agentclientprotocol/codex-acp` |
| Quick tunnel Cloudflare pour webhooks de paiement | **Écarté** | Hostname changeant, 200 requêtes en vol, pas de SSE, pas de SLA |
| « L'AI Act s'applique dès le 2 août 2026 aux agents » | **Faux** | Report au 2027-12-02 / 2028-08-02 par Règlement (UE) 2026/1744 |
