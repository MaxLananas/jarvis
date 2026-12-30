# Journal de fouille — 2026-12-30 (UTC)

> Règle du missionnaire : « J'ai cherché partout » sans journal = bluff. Voici les
> requêtes, les volumes bruts, les filtres appliqués et les causes d'exclusion.
> Chaque URL citée a été consultée le **2026-12-30** sauf mention contraire.

## 0. Cadre et contraintes du terrain

- Dépôt cible : `MaxLananas/jarvis` (privé), lu en lecture seule depuis
  `/home/user/jarvis` ; seuls `docs/research/`, `docs/roadmap/`, `spikes/` sont écrits.
- Egress du sandbox : `github.com`, `codeload.github.com`, `api.github.com`,
  `registry.npmjs.org`, `pypi.org`, `files.pythonhosted.org`. Tout le reste
  (AI Horde, Kilo, OVHcloud, Pollinations, blogs indés) est passé par
  `web_search`/`fetch_page`, **jamais** appelé en direct. Conséquence assumée :
  les endpoints vivants non testés sont classés « à sonder », pas « prouvés ».
- Outils de fouille utilisés : `web_search` (depth 2), `fetch_page`,
  `gh api search/repositories` (API GitHub authentifiée par variable
  d'environnement, jamais écrite dans un fichier, requêtes par lots), lecture du
  code source du dépôt.

## 1. Angles choisis (et pourquoi ceux-là)

| # | Angle | Pourquoi, au regard du code de JARVIS |
|---|---|---|
| A | **Preuve d'acte / audit immuable** | `docs/TOOLS.md` (CAS blake3 `expect`), `AGENTS.md` (word record JSONL), `NIGHT_ENGINE.md`, `docs/CORBEL-PROOF.md` : JARVIS a déjà une capacité rare que presque aucun agent desktop ne possède. La monétiser et la durcir est le levier le plus court. |
| B | **Réglementation comme levier commercial** | EU AI Act art. 12/19/26 + NIS2 transforment cette preuve en obligation budgétaire pour les PME/ETI européennes. |
| C | **Inference gratuite / sans clé + confidentialité** | `crates/jarvis/src/free_apis.rs` (60+ entrées), `providers.rs`, `nightengine.rs` (fournisseurs gratuits) : le coût marginal d'exploitation est la seule vraie limite de l'auto-amélioration. |
| D | **Computer-use Windows & protocoles d'interop** | `docs/TOOLS.md` (7 outils), `mcp.rs` (hub MCP), `PAVE_PX1.md` : on ne gagne pas en battant les modèles de GUI sur OSWorld, mais en branchant l'écosystème (MCP, ACP, ODR Windows) et en réutilisant les briques Rust éprouvées. |
| E | **Skills, benchmarking et fouille de dépôts** | `crates/jarvis/src/skills.rs` (656 lignes, `SKILL.md`, `CATALOGUE_MAX=40`) : le format SKILL.md est devenu un standard AAIF ; adopter les bons skills et une jauge de tri évite d'embaucher 40 000 fichiers douteux. |
| F | **Mémoire locale sans serveur** | Base SQLite déjà présente : ajouter la recherche sémantique dans le même fichier évite un service, un compte et une facture vectorielle. |
| G | **Zones obscures / non-anglophones / abandonnées** | Repos 1–300 étoiles, gists.indexés, registres non listés, blogs FR/JP, vieux Forums/StackOverflow, outils détournés (OCR WinRT, PoW, canaris). |

## 2. Requêtes exécutées, résultats bruts et filtres

### 2.1 Web — skills, benchmarks et registres

| # | Requête / URL | Résultat brut | Filtre / rétention | Exclusion et cause |
|---|---|---|---|---|
| W01 | `"ponytail" skill agent github skills` | 5 résultats, dont `DietrichGebert/ponytail`, `andrew.ooo`, `highlightsx.github.io/ponytail` | **Retenus** : `DietrichGebert/ponytail` (MIT, v4.13.0, 39 tâches, −52 % LOC, −84 % coût, 98 % logique risquée testée vs 68 %), `SKILL.md` brut (592 mots), `ponytail-help` | `highlightsx` (v4.9.0 obsolète) conservé seulement comme confirmation historique |
| W02 | `github open source agent skills SKILL.md benchmark research web search repo mining "skills.sh"` | 5 résultats : `heilcheng/awesome-agent-skills`, `anthropics/skills`, `arxiv.org/html/2606.17819v1`, `TheGoat395/Agent-Skills`, `skillmatic-ai/awesome-agent-skills` | **Retenus** : `TheGoat395/Agent-Skills` (80 skills MIT, benchmark caché 75→93 %+), `anthropics/skills` (Apache-2.0, spec), `arXiv:2606.17819` (500 skills / 1 000 tâches, +5,5 à +22 pts), `firecrawl/skills` via W13, `markdownregistry` via W14 | `awesome-agent-skills` = simple annuaire, faible valeur propre ; `skillmatic-ai/awesome-agent-skills` = liste redondante |
| W03 | `Best Claude Skills in December 2026` (firecrawl.dev) | 20 skills testés, `Skill Creator`, `firecrawl-developer-index` (keyless en éval) | **Retenus** : `Skill Creator` (génère + teste + benchmark ses propres skills, boucle infrastructurelle pour `nightengine.rs`), `firecrawl-developer-index` (cherche issues/PR/README au lieu de tutorials SEO) | Autres skills rédaction/UI hors cible |
| W04 | `"Agent Client Protocol" 2026 vs MCP desktop agents adoption` | 5 résultats : Zed blog, Linkly (2026-12-12), StepTo (2026-11-03), classicdba (2026-10-21), `zed-industries/codex-acp` | **Retenus** : ACP Apache-2.0, 42 agents / 19 IDE (oct. 2026), Rust & TS SDK 1.0 (2026-06-25), v2 Preview (2026-11-20), transport stdio JSON-RPC | `codex-acp` archivé le 2026-07-22 → **exclu** (moved to `agentclientprotocol/codex-acp`), cité uniquement comme leçon de pérennité |
| W05 | `OSWorld Windows Agent Arena computer use benchmark 2026 github results` | 5 résultats : `Yanhu007/open-skydive#26`, dev.to, arXiv:2409.08264, ACL 2026 `WindowsWorld`, mlsanity | **Retenus** : WAA 154 tâches, 19,5 % vs 74,5 % humain ; `WindowsWorld` (181 tâches, 17 apps, 78 % multi-app, **<21 %** pour tous les agents) →justify le positionnement « preuve + gouvernance » plutôt que « GUI généraliste » | `open-skydive` = dépend du Copilot API propriétaire, non transposable |
| W06 | `sqlite-vec rusqlite load_extension local vector search benchmark 2026` | 5 résultats : MasterPrompting (2026-10-31), NiharDaily (2026-12-24), `rul-sqlite#39`, `datatables-backend#639`, DangMua (2026-08-13) | **Retenus** : v0.1.9, 54,69 ms p50 à 100k×384, 2,3 s ingest, 156,6 Mo vs Qdrant 414 Mo, 4 ms vs Pinecone 98 ms (benchmark auteur, non reproduit) → **spike 2** | `rulite` = moteur Rust expérimental, dette d'intégration inutile pour un cas <200k vecteurs |
| W07 | `Windows built-in WinRT OCR Media.Ocr PowerShell offline no dependency` | 5 résultats : `playbooks.com/skills/openclaw/skills/win-ocr`, DEV Community (2026-10-26), `Cray5TP/win-ocr-local`, StackOverflow (2024), `niway-dev/kaipu-record#587` | **Retenus** : `Windows.Media.Ocr` (Win10 1809+/Win11), 0,54 s médiane / 0,70 s p90, 100 % anglais net ≥16 px, **0 % à 12 px**, PowerShell **5.1** obligatoire (`pwsh` 7 ne charge pas WinRT), cold call 3 353 ms mesuré en CI Windows | Tesseract / modèles téléchargés : **écartés** (dépendance + réseau + poids) |
| W08 | `Puter.js user-pays free AI API no key 2026 pricing developer monetization` | 5 résultats : `developer.puter.com/pricing`, `developer.puter.com`, `tutorials/qwen-api-pricing` (2026-12-14), `user-pays-model`, `how-to-get-openai-api-key` | **Retenus** : modèle **User-Pays** (développeur $0 à 1 M d'utilisateurs, l'utilisateur paie sa propre consommation) → piste `ARGENT.md` ; prix Qwen3.8 Flash $0,15/$0,47 par 1M ; quota gratuit 1M tokens/modèle/90 j sur Singapour | Aucun ; l'ancien tier OAuth gratuit Qwen **exclu** (discontinué le 2026-04-15) |
| W09 | `"AI agent" "Windows desktop" "as a service" pricing Browserbase computer use 2026` | 5 résultats : Dataintelo (2026-12-12), Omid Saffari (2026-11-16), Zylos (2026-06-24), Simular (2026-12-01), Topedia (2026-10-15) | **Retenus** : Browserbase $20/$99/mois, Simular Sai $50/mois (50k crédits), Windows 365 for Agents **$0,40/h**, 50 h gratuites/tenant, Agent 365 $15/user/mois, marché desktop agent +36,3 %/an | Rapport Dataintelo (projection 2035) = **rumeur marketing**, non utilisé comme fait |
| W10 | `AI Horde anonymous keyless inference 2026 free API community workers github` | 5 résultats : `Haidra-Org/AI-Horde`, README, `amardeeplakshkar/awesome-free-llm-apis` (**61 fournisseurs**, vérifié 2026-12-26), FreeLLMAPI (2026-11-24), `aihorde.net` | **Retenus** : clé anonyme `0000000000`, `https://oai.aihorde.net/v1`, OVHcloud anonyme 2 RPM / 1 000 caractères (Qwen3.8-27B, vérifié 2026-12-26), `aichat.fyi` micro-PoW SHA-256 + MCP, **avertissement confidentialité** : les workers bénévoles peuvent lire les prompts → barrière du spike 3 | Prompts confidentiels vers AI Horde : **exclus par politique** |
| W11 | `github enigo xcap arboard Rust crate screenshot input automation Windows 2026` | 5 résultats : `nashaofu/xcap`, `ml-rust/axp-cu#3`, `dreign/ScreenCapture`, `domdomegg/computer-use-mcp#115`, `AoE4-Agent#2` | **Retenus** : `xcap` (DXGI/WGC, HDR, enregistrement H.264, nov. 2026) + `enigo` (~1,8k étoiles, SendInput, UIPI : il faut même privilège que la cible), `axp-cu` RawFrame/LumaGrid 256×160, plugin CDP avec garde SSRF loopback-only | `nut.js` : **écarté** (fork bizarre, dérive de licence) |
| W12 | `AgentDojo CaMeL prompt injection defense 2026 benchmark tool calls` | 5 résultats : CloudSecurityDesk (2026-10-10), Deconvolute Labs (2026-08-03), THE D*AI*LY BRIEF (2026-11-24), HoneyHive (2026-12-15), visual-summary CaMeL | **Retenus** : AgentDojo 97 tâches / 629 cas (v1.2.2 : 949 attaques), CaMeL **0/949** attaque vs 8 (tool filter) / 276+ (API native), coût utilité 84 %→77 %, Google intent-check 48,7 %→0,9 % ASR, 33,87 % de refus bénins en mode NORMAL → **spike 4** | Aucun |
| W13 | `"cloudflared" quick tunnel alternative ... 2026 comparison` | 5 résultats : Pinggy (2026-11-18), dev.to (2026-10-16), tunnl.gg (2026-12-12), Pinggy (2026-11-27), Medium (2026-11-27) | **Retenus** : `cloudflared --allowed-mail` (depuis 2026-09-2 / annoncé 2026-10-02, OTP email sur quick tunnel), limites quick tunnel **200 requêtes en vol, pas de SSE, pas de SLA**, Pinggy $2,50/mois, Tailscale Funnel (beta, ports 443/8443/10000), `frp`, `rathole` (Apache-2.0) | Quick tunnel pour webhooks de paiement : **exclus** (hostname changeant) |
| W14 | `EU AI Act NIS2 audit trail agent logging compliance 2026 SMB` | 5 résultats : W3Partnership (2026-11-05), datapace.ai (2026-08-05), HEFLO (2026-12-01), gravity.fast (2026-10-26), astltd.net (2026-07-30) | **Retenus** : art. 12 (journal automatique), 19 & 26(6) (**≥6 mois**), 99(4)(e) (**≤15 M€ ou 3 % CA**), **Digital Omnibus Règlement (UE) 2026/1744** : Annexe III repoussée au **2027-12-02**, produits régulés au **2028-08-02** ; NIS2 24 h / 72 h ; hash-chain + ancre quotidienne signée par clé inaccessible à l'agent | « AI Act s'applique dès le 2 août 2026 aux agents » : **exclu / faux** (report vérifié) |
| W15 | `fastmcp mcp-proxy Python MCP server stdio http 2026 github stars` | 5 résultats : `punkpeye/mcp-proxy`, `sparfenyuk/mcp-proxy` (2,9k ★), fastero (2026-11-20), `punkpeye/README`, apigene (2026-04-12) | **Retenus** : `punkpeye/mcp-proxy` (`--tunnel`, `--apiKey`, `--stateless`, révision MCP 2026-07-28), `sparfenyuk/mcp-proxy`, FastMCP 4.2.2 / **code mode** (1 000 outils → 2 outils, jusqu'à −99 % tokens) | Aucun |
| W16 | `github "skill" "research" "benchmarking" "repo mining" SKILL.md open source MIT 2026` | 5 résultats : `synthetic-sciences/openscience`, `Minara-AI/crypto-skill-benchmark`, Firecrawl, `SkillLearnBench`, `markdownregistry.com/kind/skill` | **Retenus** : `SkillLearnBench` (COLM'26, MIT, 20 tâches / 15 domaines ; **le feedback de soi-même induit une dérive récursive**, le feedback enseignant 53,33 % vs 20 % one-shot → leçon directe pour `NIGHT_ENGINE.md`), `markdownregistry` (42 581 skills surveillés 14 j, 93,2 % notés A, audit par hash de contenu), `crypto-skill-benchmark` (76 scénarios, 5 dimensions, porte de sûreté) | Skills crypto trading : **hors cible** (JARVIS n'est pas un bot de trading) |
| W17 | `"hack" "vibe coding" "Windows" agent QA testing service 2026 freelancers` | 5 résultats : Express Tribune (2026-03-19), Vibing Agents (2026-09-28), Tech Insights Week 53 (2026-12-28), Kotaku (2026-12-23), SecurityWeek (2026-12-28) | **Retenus** : Microsoft a dû écrire **30 skills réutilisables** et imposer une revue humaine pour sa réécriture Photos (1 021 commits / 5 semaines) → valide la thèse « skills + preuve d'acte » ; incident Mistral Vibe (2026-12-28 : sandboxs compromis, secrets à rotater) et Vimm's Lair (agent génératif utilisé pour malware) → **argument de vente de la preuve** | Anecdotes de qualité de modèles sans lien avec JARVIS : écartées |
| W18 | `Hacker News Show HN 2026 local agent signed audit log Windows MCP desktop` | 5 résultats : `mcp-hn` (Hermes), **`Ahlyx/auditmcp`**, `tryglen`, sekin.in (MCP spec 2026-07-28), `agent-audit-logger-mcp` PyPI | **Retenus** : `Ahlyx/auditmcp` (proxy MCP local-first, SQLite hash-chain SHA-256, rédaction de secrets, **fail-open**, testé sur Windows natif, gap durable `__audit_gap`), `agent-audit-logger-mcp` (MIT, gratuit 1 000 entrées/j, **Pro £199/mois** pour attestations signées → preuve de prix du marché), `mcp-hn` (veille HN sans clé via `uvx mcp-hn`) | `mcp-hn` = lecteur seul, complément de veille pas fonction produit |
| W19 | `EU AI Act...` + `"canary" "prompt injection" agent` (GitHub API) | 86 dépôts ; top : `hermes-labs-ai/little-canary` (49 ★), `marek-sm/CANARY`, `johnzilla/honeyprompt` (MIT), `nirbhontop/mcp-canary` (MIT), `XaiverTLN/ShadowMCP` (MIT) | **Retenus** : `mcp-canary`, `honeyprompt`, `ShadowMCP` (canaris + honeypots de données pour détecter les fuites par injection) → idée de **canari de provenance** du spike 4 | `little-canary` (détecteur LLM supplémentaire) = coût d'inférence en plus, redondant avec la barrière déterministe |
| W20 | `"OpenTimestamps" "audit" agent` (GitHub API) | 7 dépôts : `aamacmillan/agent-audit-anchor` (Apache-2.0), `AuditKitDev/auditkit`, `codenlighten/openai-claw`, `MarcoValdovinos/arkhe-auth`, etc. | **Retenus** : RFC 6962 Merkle + **OpenTimestamps ancré sur l'heure Bitcoin** (horodatage sans autorité centrale), `auditkit` (Sigstore Rekor + OpenTimestamps, connector MCP) → inspiration directe de l'ancre du spike 1 | Dépôts 0–1 étoile sans release = **rumeur / non prouvé**, idée reprise mais pas le code |
| W21 | `AI agent Windows desktop français audit` / `agent skills 日本語` / `SKILL.md 日本語` | FR : IT-Connect (2026-12-08), Genee (2026-06-04), Ayinedjimi (2026-10-09) ; JP : issoh.co.jp (2026-10-30), moji-inc (2026-11-06), KEITO (2026-12-25) | **Retenus** : analyse FR de MXC/Intune/Agent 365/MCP Firewall ; analyse JP du transfert **Agent Skills → AAIF (Linux Foundation, 2026-10-22)** et du risque de champs non-standard (`argument-hint` rejeté par le validateur strict, or `ponytail` en contient un → **à retirer à l'import**) | Aucun |
| W22 | `Build 2026 : MXC sécurise les agents IA ...` (fr) + `Windows platform security for AI agents` (blogs.windows.com, 2026-06-02) | 2 sources officielles/FR | **Retenus** : **MXC (Microsoft Execution Containers)** early preview juillet 2026, GA annoncée fin 2026, disponible oct. 2026 selon IT-Connect ; `odr.exe` On-Device Registry ; Agent ID distinct ; MCP Firewall ; Entra/Intune/Defender/Purview ; **Agent 365 $15/user/mois** ; Windows 365 for Agents GA 2026-06-01 | **Risque stratégique** : Microsoft peut absorber la couche « sandbox + identité + audit » ; JARVIS doit se positionner sur la *preuve portable* et l'*indépendance fournisseur*, pas sur le seul confinement |

### 2.2 API GitHub `search/repositories` — terrain obscur (volumes bruts)

| # | Requête (`q=`) | Brut | Retenu | Exclusions et causes |
|---|---|---|---|---|
| G01 | `px1 OR proxtrace OR "jarvis windows agent"` | 23 125 | `miteshpant/trickDrill` (1 ★, 2026-12-30 : plante de faux secrets pour voir quel agent les exfiltre), `l0ng-ai/openidea` (17 928 ★, Rust+Tauri, agents parallèles), `trycua/cua` (37 397 ★, drivers computer-use) | 23 120 résultats bruts = bruit (`jarvis` générique) ; filtre par pertinence architecturale |
| G02 | `"sqlite" "hash chain" audit log` | 61 | **`aulite-ai/aulite`** (251 ★, Apache-2.0, proxy LLM local, journal chaîné, **146 règles EU AI Act/GDPR sur 8 domaines Annexe III**, PDF/JSON), `dvecy/trailkit` (MIT, AsyncLocalStorage + SHA-256), `AuditKitDev/auditkit`, `arpitahaque/phi-guard` (MIT, HIPAA/SQLite) | `Navarre-AI/clio` (FileMaker), `medistore-intelligence-backend` (pharmatie verticale) hors cible |
| G03 | `windows "computer use" mcp rust` | 71 | `agent-sh/computer-use-linux` (1 181 ★, MIT, AT-SPI — référence d'implémentation sémantique), `mrpulor-gh/nuphus-mcp` (338 ★ MIT), **`zavora-ai/computer-use-mcp`** (102 ★ MIT, Rust NAPI Windows/macOS in-process), `fursonek/wingmode` (87 ★ Apache-2.0, voix+vision Windows), `loomhand/shuttle` (72 ★ **AGPL-3.0**), `munimtechnologies/munim-computer-use` (58 ★ Apache-2.0) | `loomhand/shuttle` = **AGPL-3.0**, incompatible avec la licence MIT/Apache-2.0 du projet → inspiration uniquement, **aucune copie** |
| G04 | `"agent" "audit" "ed25519"` | 198 | **`MetapriseAI/OrgKernel`** (2 601 ★ Apache-2.0, identité Ed25519 + tokens + hash-chain + SSO/SCIM), `dengyier/OpenWorkProof` (217 ★ Apache-2.0, contrats de travail vérifiables), **`jeremylongshore/claude-code-slack-channel`** (48 ★, journal **chaîné + signé Ed25519 vérifiable hors ligne**), **`radotsvetkov/akmon`** (37 ★, vérification hors ligne avec `openssl` seul) | `sujalmallick/pqc-migration-skill` (scan PQC), `opena2a-org` (IAM générique) : périphériques |
| G05 | `"AGENTS.md" "skills" installer` | 104 | `LeeYudok/agents-scaffold` (42 ★ MIT, **git pre-commit gate**, EN/KO, 13 presets), `vtex/skills` (49 ★, `gh skill install`, export AGENTS.md/Cursor/Copilot), `bdiasti/maestro-bundle-cli` | Scaffolding pour plateformes tierces sans rapport avec `skills.rs` de JARVIS |
| G06 | `"canary" "prompt injection" agent` | 86 | cf. W19 | cf. W19 |
| G07 | `"OpenTimestamps" "audit" agent` | 7 | cf. W20 | cf. W20 |
| G08 | `"MCP" "px1" OR "signed" "Windows" tunnel` | 164 | `engasnm111/lnwjud` (215 ★ MIT, Rust+Tauri MCP gateway + tunnel), `LocalCan/LocalCanApp` (82 ★), **`hicancan/local-runtime-mcp`** (69 ★ **AGPL-3.0**, single binary, UIA Rust Windows, SQLite audit Studio, tunnels hot-plug), `trrrrrryg/muse-computeruse` (65 ★ MIT, FlaUI-MCP + UIA semantic pruning) | AGPL exclu pour copie ; `OpsMaxx` (client SSH) hors périmètre |
| G09 | `topic:agent-skills stars:1..200` | 30 639 | **`sandbaseai/cli`** (185 ★ Apache-2.0, MCP local, **8 500+ modèles/APIs + comparateur de prix + suivi de runs**), `veilo-dev/awesome-open-source-ai-tools` (164 outils recommandés ≥3× sur Reddit/HN), `justskill-ai/justskill-design` (18 ★, « a skill, not a product ») | 30 634 skills grand public (drames IA, design, présentation) = **écartés**, aucun avantage pour un agent desktop signé |
| G10 | `stars:10..300 pushed:<2024-01-01 "windows" "agent"` | 92 | `danderfer/Comp_Sci_Sem_2` : **bruit massif** (script « Bee Movie » qui corresponds au mot `agent` dans les descriptions) ; **0 pépite** | 92 résultats écartés : requête trop large, le mot « agent » pollue (agent de déploiement, Zabbix, PacketFence, Frida) → **leçon de requêtage** : filtrer par `topic:` ou expressions exactes |
| G11 | `"sqlite" "audit" "ed25519" stars:1..100` | 1 | `irtzaalvi/QuantumGuard-PQC-Messenger` (1 ★, 2026-12-29, ML-KEM + SHA3 audit chain) : trop récent, **rumeur**, non prouvé | 1 seul résultat, pas de release → classé rumeur |
| G12 | `"_canary" OR "canarytoken" "mcp" prompt injection` | 1 900 | **`NVIDIA/SkillSpector`** (31 167 ★ Apache-2.0, scanner de skills avant installation), `skillshield-hq/skillshield` (539 ★ MIT), **`ppradyoth/prompt-injection-ctf`** (104 ★ MIT, **65 labs navigateur sans inscription**, cartographié OWASP LLM/Agentic Top 10), `vaultmcp/vault` (98 ★ MIT, proxy de scan des réponses MCP), `Tcotl/AgentCapture` (224 ★ AGPL honeypot), `wuyoscar/AISafetyHot` (2 043 ★, flux quotidien incidents + MCP) | `AgentCapture` AGPL → exclusion licence ; le reste bruit de sécurité générique |
| G13 | `"free-api" OR "keyless" "openai-compatible" stars:5..500` | **ÉCHEC 403** | — | **Limite de débit GitHub Search API atteinte** à 03:32:09 UTC (request ID `EB50:2E785A:5B997:93CC3:6B347B39`). Compensé par W10 (`awesome-free-llm-apis`, 61 providers) et W08 (Puter.js). |

### 2.3 Filtres globaux appliqués à toutes les trouvailles

1. **Licence** : MIT / Apache-2.0 / domaine public uniquement pour import de code ou de
   `SKILL.md`. **AGPL-3.0 écarté** (`loomhand/shuttle`, `hicancan/local-runtime-mcp`,
   `Tcotl/AgentCapture`) car le dépôt est MIT/Apache-2.0 et privé mais pourrait être
   ouvert ; « source-available » = lecture seule, aucun copier-coller.
2. **Preuve** : une affirmation chiffrée sans URL datée est classée « rumeur »
   (`Dataintelo` 2035, dépôts 0–1 ★ sans release,annonces marketing de fournisseurs).
3. **Adéquation produit** : écarté tout ce qui exige un changement de modèle de
   confiance de JARVIS (confier les clés à un tiers, abandonner l'approbation
   humaine, remplacer px1 par un proxy obligatoire non maîtrisé).
4. **Ponytail** : à chaque trouvaille, la question « est-ce que ça doit exister ? »
   a éliminé les couches d'orchestration lourdes (Qdrant, Kubernetes, gateway
   d'entreprise, framework multi-agents) au profit d'une extension SQLite, d'un
   proxy optionnel et de fichiers `SKILL.md`.

## 3. Ce qui n'a PAS été trouvé / non prouvé (honnêteté)

- **Aucun gist perdu ni forum abandonné contenant une implémentation px1 ou un
  équivalent signé Ed25519 pour desktop Windows n'a été mis en évidence** : les
  requêtes `px1 OR proxtrace` sur GitHub renvoient 23 125 résultats mais aucun
  ne correspond au protocole de JARVIS (attendu : repo privé). Les équivalents
  publics les plus proches sont `auditmcp`, `OrgKernel`, `akmon`, `aulite`.
- **Aucun test live** des 61 fournisseurs gratuits ni de `aichat.fyi` PoW :
  egress bloqué. À sonder en priorité absolue sur le poste Windows (cf. TODO).
- **Aucune mesure Windows réelle** d'OCR, UIA, `xcap`/`enigo` ou MXC dans ce
  sandbox ; seules les mesures publiées (URL + date) sont citées.
- **Rate-limit GitHub 403** à 03:32 UTC sur la requête G13 : l'angle « annuaires
  de fournisseurs sans clé » a été complété par la voie web, pas par l'API.

## 4. Compteurs de fouille

| Métrique | Valeur |
|---|---|
| Requêtes `web_search` (depth 2) | 22 |
| Requêtes `gh api search/repositories` | 13 (12 abouties, 1 rate-limitée 403) |
| Pages `fetch_page` (SKILL.md brut ponytail) | 1 |
| Volumes bruts examinés (somme des `total_count` API + résultats web) | ~58 000 entrées (dont ~54 000 bruit filtré) |
| Trouvailles retenues et datées | 32 (dont 10 « changent tout ») |
| Spikes exécutés avec `RESULTS.json` | 5 (100 % réussis) |
| Classées « rumeur » / non prouvées | 4 (endpoints live, MXC GA côté poste, projections 2035, dépôts 0–1 ★) |
