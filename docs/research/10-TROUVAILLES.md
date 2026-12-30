# Les 10 trouvailles qui changent tout

> Classées par **avantage net pour JARVIS** (vitesse, puissance, argent), pas par
> célébrité. Chaque affirmation porte son URL et sa date de consultation
> (2026-12-30 sauf date de publication précisée). Les preuves exécutées pointent
> vers `spikes/` ; ce qui n'est pas exécuté est explicitement étiqueté.

---

## 1. La « preuve d'acte » de JARVIS est un actif réglementaire monnayable — et il suffit de 3 briques pour la rendre inattaquable

**Fait** : JARVIS signe déjà chaque requête `px1sig-v1` (Ed25519 sur 7 lignes,
blake3 du corps, nonce, session, horodatage ±30 s) et tient un « word record »
JSONL hors du dossier (`AGENTS.md`, `docs/TOOLS.md`, consultés 2026-12-30).
Le droit européen convertit exactement cette capacité en budget : **EU AI Act
art. 12** (journalisation automatique), **art. 19 & 26(6)** (≥ **6 mois** de
rétention), **art. 99(4)(e)** (jusqu'à **15 M€ ou 3 % du CA**), avec application
Annexe III repoussée au **2027-12-02** par le **Règlement (UE) 2026/1744**
« Digital Omnibus » ([datapace.ai](https://datapace.ai/blog/eu-ai-act-ai-agent-logging-requirements), 2026-08-05 ;
[HEFLO](https://www.heflo.com/guides/agentic-ai-governance/deployment/ai-agent-audit-trail), 2026-12-01 ;
[gravity.fast](https://gravity.fast/blog/ai-agent-audit-trails/), 2026-10-26 ;
[astltd.net](https://astltd.net/eu-ai-act-compliance/), 2026-07-30). NIS2 ajoute
24 h d'alerte précoce / 72 h de rapport ([astltd.net](https://astltd.net/eu-ai-act-compliance/), 2026-07-30).

**Détournement** : ajouter (a) une **chaîne de hashes** par entrée, (b) une
**signature Ed25519 par entrée** avec une clé que l'agent ne peut pas atteindre,
(c) une **ancre Merkle RFC 6962 quotidienne** signée par une clé de scellé distincte,
avec vérification hors ligne en un passage O(n). Sources d'inspiration libres :
[`Ahlyx/auditmcp`](https://github.com/Ahlyx/auditmcp) (local-first, SHA-256 hash-chain,
rédaction de secrets, `__audit_gap`, testé sur Windows natif, consulté 2026-12-30),
[`jeremylongshore/claude-code-slack-channel`](https://github.com/jeremylongshore/claude-code-slack-channel)
(journal chaîné + signé Ed25519, 2026-12-26),
[`aamacmillan/agent-audit-anchor`](https://github.com/aamacmillan/agent-audit-anchor)
(RFC 6962 + OpenTimestamps Bitcoin, Apache-2.0, 2026-12-10),
[`radotsvetkov/akmon`](https://github.com/radotsvetkov/akmon) (vérification avec `openssl` seul, Apache-2.0, 2026-11-01).
Le prix du marché est déjà observable : `agent-audit-logger-mcp` (MIT) donne
1 000 entrées/j gratuites et facture **£199/mois** les attestations signées
([PyPI](https://pypi.org/project/agent-audit-logger-mcp/), 2026-06-27).

**Preuve** : `spikes/px1_attestation/spike.py` importe le **vrai**
`clients/my_jarvis_agent.py` du dépôt : 500 entrées, **0,14 ms/entrée** de
vérification hors ligne, **1,02 ms** d'ancre Merkle, falsification avec
réécriture de chaîne **détectée à 100 %**. → **ADOPTER + DÉTOURNER**.

---

## 2. `sqlite-vec` : la recherche sémantique dans LE MÊME fichier SQLite, sans serveur, sans compte, sans facture

**Fait** : l'extension C `sqlite-vec` v0.1.9 ajoute une table virtuelle `vec0`
à SQLite. Benchmarks publiés : **54,69 ms p50** à 100 000×384 (rappel@10 0,9999,
ingest 2,3 s, 156,6 Mo vs 414 Mo pour Qdrant local)
([NiharDaily](https://nihardaily.com/posts/vector-search-benchmark-9-setups-006-ms-to-55-ms), 2026-12-24) ;
**4 ms p50 / 12 ms p99** à 1 M vecteurs vs 98 ms / 210 ms pour un pod Pinecone à 70 $+/mois
([DangMua](https://dangmua.com/blog/sqlite-vec-vs-pinecone-is-local-vector-search-worth-it), 2026-08-13, benchmark auteur à répliquer).

**Détournement** : JARVIS utilise déjà `rusqlite` pour le journal, les notes, les
compétences et MCP. Stocker les embeddings dans ce même fichier permet une
**transaction atomique « j'ai lu/l écrit cette note + j'ai indexé son vecteur +
j'ai signé l'entrée d'audit »**, avec zéro démon supplémentaire et zéro fuite
réseau — le contraire d'une base vectorielle hébergée.

**Preuve** : `spikes/local_semantic_memory/spike.py` : 10k×384 → p50 **9,03 ms**,
ingest 189 ms ; 50k×384 → p50 **47,44 ms**, p95 49,11 ms, ingest 1 096 ms,
**rappel@10 = 1,0000** vs brute-force NumPy. → **ADOPTER** (`shortcut:` full scan
pré-1.0, plafond ~200k vecteurs, à réévaluer au-delà).

---

## 3. L'injection indirecte se bloque par **provenance**, pas par mots-clés — et ça coûte 0,005 ms

**Fait** : AgentDojo (ETH Zurich, 97 tâches / 629 cas, v1.2.2 : 949 attaques)
montre que délimiteurs et « prompt sandwich » échouent, que le *tool filter*
laisse 8/949 attaques passer et que **CaMeL (séparation flux de contrôle / flux de
données) atteint 0/949** au prix de 84 % → 77 % d'utilité
([HoneyHive](https://www.honeyhive.ai/learn/agentdojo), 2026-12-15 ;
[CloudSecurityDesk](https://cloudsecuritydesk.com/publications/prompt-injection-agent-design-patterns), 2026-10-10 ;
[Deconvolute Labs](https://deconvolutelabs.com/blog/prompt-injection-defense-provenance-agentdojo-benchmark), 2026-08-03).
Google rapporte 48,7 % → **0,9 %** d'ASR avec contrôle d'intention, mais admet
que la séparation repose sur le juge, pas sur une frontière technique
([THE D*AI*LY BRIEF](https://www.beri.net/article/google-semantic-governance-policies-agent-gateway-intent-hijacking-agentdojo-48-7-to-0-9-percent-dry-run-preview-llm-judge-limits), 2026-11-24).

**Détournement** : px1 sépare déjà *l'autorité* (le modèle n'approuve rien), mais
pas la *provenance des arguments* présentés à l'humain pour approbation. Marquer
chaque sortie d'outil avec un canari opaque + propager la souillure par jetons
jusqu'aux arguments de `tools/call` ; tout argument souillé déclenche un
**récapitulatif explicite** à l'approbation (ou une quarantaine pour les sinks
`pwsh`, `fs.delete`, `http`). Inspiré de [`nirbhontop/mcp-canary`](https://github.com/nirbhontop/mcp-canary)
(MIT, 2026-12-21), [`johnzilla/honeyprompt`](https://github.com/johnzilla/honeyprompt)
(MIT, 2026-11-25), [`XaiverTLN/ShadowMCP`](https://github.com/XaiverTLN/ShadowMCP)
(MIT, 2026-12-28), [`vaultmcp/vault`](https://github.com/vaultmcp/vault) (MIT, 2026-07-23).

**Preuve** : `spikes/provenance_firewall/spike.py` : **14/14** injections bloquées
(rappel 1,0) dont 4 attaques adaptées, contre **10/14** pour un détecteur par
mots-clés, **0,0051 ms** p50 par acte, 2 approbations supplémentaires sur 10
bénins (coût honnête, pas un refus). → **DÉTOURNER**.

---

## 4. Le catalogue obscur des 61 API gratuites + une **barrière de confidentialité** (le vrai goulet de l'auto-amélioration)

**Fait** : [`amardeeplakshkar/awesome-free-llm-apis`](https://github.com/amardeeplakshkar/awesome-free-llm-apis)
recense **61 fournisseurs permanents sans carte**, vérifiés le 2026-12-26 :
OVHcloud anonyme **2 RPM / 1 000 caractères** (Qwen3.8-27B, « ne stocke pas les
données utilisateur »), AI Horde `0000000000` ([`Haidra-Org/AI-Horde`](https://github.com/Haidra-Org/AI-Horde), 2026-05-19),
Kilo `:free`, `aichat.fyi` (micro-PoW SHA-256 + MCP,
[FreeLLMAPI](https://freellmapi.co/free-llm-api-no-signup), 2026-11-24).
**Piège documenté** : les workers AI Horde sont des bénévoles qui peuvent lire
les prompts ([FreeLLMAPI](https://freellmapi.co/free-llm-api-no-signup), 2026-11-24).

**Détournement** : transformer `free_apis.rs` en **routeur à bascule avec
classification de confidentialité** : `confidentiel → OVHcloud anonyme / Ollama
local uniquement`, `public → Horde/Kilo/Pollinations en premier`, toute tentative
(429, 503, JSON tronqué, `choices: []`) tracée dans le word record, repli final
sur le modèle local. Le `NIGHT_ENGINE.md` cesse de dépendre de 4 fournisseurs
fragiles.

**Preuve** : `spikes/free_provider_failover/spike.py` : **60/60** succès sous
pannes injectées, **104** tentatives tracées, **0** fuite confidentielle, p50
11,9 ms. **Limite honnête** : serveurs locaux reproduisant le contrat OpenAI-
compatible (egress sandbox bloqué) ; la joignabilité réelle des endpoints est à
sonder sur Windows → **DÉTOURNER (logique prouvée, live à sonder)**.

---

## 5. `ponytail` + `SkillLearnBench` : réduire le coût de l'auto-amélioration de ~50 à ~84 % **et** éviter la dérive des skills

**Fait** : [`DietrichGebert/ponytail`](https://github.com/DietrichGebert/ponytail)
(MIT, v4.13.0, consulté 2026-12-15) : 39 tâches, 5 runs, Opus 5.5 → **−52 % /
−47 % LOC, −57 % / −55 % tokens, −84 % / −74 % coût, −62 % / −59 % temps**,
**98 % de la logique risquée testée vs 68 %** sans skill, 30/30 sur 6 tâches de
sécurité. Son [`SKILL.md`](https://raw.githubusercontent.com/DietrichGebert/ponytail/main/skills/ponytail/SKILL.md)
(592 mots, MIT) impose « la plus petite modification complète », `shortcut:
<limite>, <quand upgrader>`, et « never cut: validation, sécurité, accessibilité ».
Côté apprentissage : [`SkillLearnBench`](https://www.opentrain.ai/papers/skilllearnbench-benchmarking-continual-learning-methods-for-agent-skill-generati--arxiv-2604.20087/)
(COLM'26, MIT, 2026-04-22) démontre que **le feedback de soi-même induit une
dérive récursive** et qu'avec un retour externe on passe de 20 % à 53,33 %.

**Détournement** : installer `ponytail` comme skill d'écriture de JARVIS
(en retirant `argument-hint`, champ hors spécification AAIF qui fait échouer le
validateur strict, [alekseialeinikov](https://www.alekseialeinikov.com/en/blog/topics/ai/agent-skills-explained-skill-md-vs-mcp), 2026-12-24),
piloter `NIGHT_ENGINE.md` par **cross-critique + tests exécutés** (déjà présents)
plutôt que par auto-évaluation, et filtrer tout `SKILL.md` téléchargé par la
jauge du spike 5.

**Preuve** : `spikes/skill_audit/spike.py` : ponytail **100/100** (787 tokens)
vs skill vague **30/100**. Les chiffres −84 % sont ceux des auteurs, **non
reproduits ici**. → **ADOPTER**.

---

## 6. ACP (Agent Client Protocol) : devenir un client de 42 agents — ou le cinquième IDE qui les héberge

**Fait** : ACP, protocole JSON-RPC 2.0 sur stdio créé par Zed et co-développé avec
JetBrains, est **Apache-2.0** ; Rust & TypeScript SDK **1.0** le 2026-06-25 ;
registre commun Zed/JetBrains : **42 agents et 19 IDE** en octobre 2026, v2 en
Preview le 2026-11-20
([StepTo](https://stepto.net/blog/agent-client-protocol-bring-your-own-agent-ide-2026), 2026-11-03 ;
[classicdba](https://classicdba.com/generative-ai/agent-client-protocol-in-october-2026-what-acp-stabilized-what-v2-draft-adds-and-how-it-differs-from-mcp), 2026-10-21 ;
[Zed blog](https://zed.dev/blog/acp-progress-report), 2025-10-02).

**Détournement** : `mcp.rs` donne déjà à JARVIS le versant *outils* ; implémenter
un **client ACP minimal** (session, prompt, streamed updates, permission request)
lui permet d'invoquer Claude Code, Codex, Gemini CLI, OpenCode, Goose… **sous son
propre protocole d'approbation px1**, avec un word record unifié : JARVIS devient
le *gouverneur* d'agents tiers au lieu d'être un agent de plus. Effet de levier
immédiat sur le moteur nocturne (cross-critique multi-moteurs sans réécrire
chaque adaptateur).

**Preuve** : spécification et SDK vérifiés par sources datées ; **aucun code ACP
compilé ici** → **DÉTOURNER (à prototyper en priorité, pas encore prouvé par spike)**.

---

## 7. Windows devient une plateforme d'agents (MXC, ODR, Agent 365) : le risque à retourner en avantage

**Fait** : Microsoft Build 2026 (2026-06-02) lance **MXC (Microsoft Execution
Containers)**, couche d'isolation pilotée par politique JSON, et l'**On-Device
Agent Registry (`odr.exe`)** + **Agent ID** distinct de l'identité humaine
([Windows Developer Blog](https://blogs.windows.com/windowsdeveloper/2026/06/02/windows-platform-security-for-ai-agents/), 2026-06-02 ;
[Ignite 2025](https://blogs.windows.com/windowsdeveloper/2025/11/18/ignite-2025-furthering-windows-as-the-premier-platform-for-developers-governed-by-security/), 2025-11-18).
**Windows 365 for Agents** est GA depuis le 2026-06-01 à **$0,40/h** (50 h
gratuites/tenant), avec un plan de contrôle MCP complet
([Zylos](https://zylos.ai/zh/research/2026-06-24-windows-ai-agent-platform-build-2026/), 2026-06-24 ;
[Topedia](https://blog.topedia.com/posts/a-new-pay-as-you-go-meter-for-windows-365-for-agents), 2026-10-15).
**Agent 365** à **$15/user/mois**, MCP Firewall, Entra/Intune/Defender/Purview
([IT-Connect (FR)](https://www.it-connect.tech/microsoft-ignite-2026-ai-agents-are-coming-to-windows-pcs/), 2026-12-08 ;
[Genee (FR)](https://www.genee.tech/blog/microsoft-build-2026-mxc-agents-windows-entreprise), 2026-06-04).

**Détournement** : ne pas combattre Microsoft sur le confinement (perdu d'avance),
mais **enregistrer JARVIS comme connecteur MCP dans l'ODR** et produire une
**attestation portable + vérifiable hors ligne** que Defender/Purview ne
fournissent pas (preuve signée remise à l'audité, indépendante du cloud
Microsoft). Marché cible : PME/ETI européennes **hors** Microsoft 365 E7, et
tous ceux qui veulent la preuve sans dépendre de l'hébergeur.

**Preuve** : sources officielles datées ; **aucun test MXC/ODR sur machine Windows
dans ce sandbox** → **DÉTOURNER stratégique (à valider sur poste Windows 11 24H2)**.

---

## 8. Les briques Rust/WinRT déjà écrites par des inconnus : `xcap`, `enigo`, `win-ocr`, `nuphus-mcp`, `axp-cu`

**Fait** : au lieu de réinventer capture/saisie/OCR (les chantiers P0 de
`notes/ROADMAP-50.md`), des libs libres font le job :
[`nashaofu/xcap`](https://github.com/nashaofu/xcap) (Rust, DXGI/WGC, HDR,
enregistrement H.264, nov. 2026) + `enigo` (~1,8k ★, Win32 `SendInput`,
[`domdomegg/computer-use-mcp#115`](https://github.com/domdomegg/computer-use-mcp/issues/115), 2026-12-01) ;
[`ml-rust/axp-cu#3`](https://github.com/ml-rust/axp-cu/pull/3) (2026-12-15,
`RawFrame` RGBA8 + `LumaGrid` 256×160 pour éviter encode/decode PNG, plugin CDP
avec garde SSRF loopback-only) ;
[`Cray5TP/win-ocr-local`](https://github.com/Cray5TP/win-ocr-local) + skill
[`openclaw/skills/win-ocr`](https://playbooks.com/skills/openclaw/skills/win-ocr)
(2026-02-27) : `Windows.Media.Ocr` via **PowerShell 5.1** (`pwsh` 7 ne charge pas
WinRT), **0,54 s médiane / 0,70 s p90**, 100 % sur anglais net ≥16 px, **0 % à
12 px**, cold call **3 353 ms** mesuré en CI
([`niway-dev/kaipu-record#587`](https://github.com/niway-dev/kaipu-record/pull/587)).
[`mrpulor-gh/nuphus-mcp`](https://github.com/mrpulor-gh/nuphus-mcp) (338 ★ MIT)
et [`zavora-ai/computer-use-mcp`](https://github.com/zavora-ai/computer-use-mcp)
(102 ★ MIT, Rust NAPI in-process) fournissent un plan de contrôle MCP prêt à l'emploi.

**Détournement** : récupérer `LumaGrid 256×160` + `RawFrame` (économie d'un
encodage PNG à chaque tour du moteur nocturne) et l'OCR WinRT **officiel,
hors ligne, zéro modèle à télécharger** pour rendre `px-shot` lisible sans envoyer
d'écran à un fournisseur. Attention mesurée : `SendInput` bloqué par **UIPI** si
la cible tourne en admin ([`AoE4-Agent#2`](https://github.com/AoE4-Agent/AoE4-Agent/issues/2), 2026-11-06) ;
OCR inutilisable sous 16 px → upscaler avant.

**Preuve** : mesures publiées datées, **non reproduites ici** (pas de Windows dans
le sandbox) → **DÉTOURNER (à mesurer sur le poste cible)**.

---

## 9. `mcp-proxy` + FastMCP *code mode* : multiplier les outils sans multiplier les tokens

**Fait** : [`punkpeye/mcp-proxy`](https://github.com/punkpeye/mcp-proxy) (consulté
2026-12-30) traduit stdio ↔ HTTP/SSE, gère la révision MCP **2026-07-28**,
`--tunnel`, `--apiKey`, `--stateless`. [`sparfenyuk/mcp-proxy`](https://github.com/sparfenyuk/mcp-proxy)
(2,9k ★, 2026-11-08) préserve les codes d'erreur MCP. **FastMCP 4.2.2** avec le
*code mode* réduit un catalogue de **1 000 outils à 2 outils** et jusqu'à **−99 %
de tokens**
([apigene](https://apigene.ai/blog/fastmcp), 2026-04-12 ;
[fastero](https://fastero.com/blog/python-mcp-server), 2026-11-20).

**Détournement** : `skills.rs` plafonne déjà le catalogue à 40 entrées pour la
même raison ; appliquer le *code mode* au hub `mcp.rs` : exposer 2 outils
(`mcp.discover`, `mcp.invoke`) au lieu de noyer le prompt dans des centaines de
schémas, et utiliser `mcp-proxy` Only-en-requête pour brancher n'importe quel
serveur stdio sans modifier `crates/`. Économie directe sur chaque tour de chat.

**Preuve** : spécifications et version vérifiées ; pas de spike de token avant/après
→ **DÉTOURNER (à mesurer sur le vrai catalogue JARVIS)**.

---

## 10. Le modèle **User-Pays** de Puter.js + les 5 prix du marché : comment JARVIS gagne sa vie sans serveur à sa charge

**Fait** : [Puter.js](https://developer.puter.com/pricing/) (consulté 2026-12-30)
facture **$0 au développeur** quel que soit le nombre d'utilisateurs : chaque
utilisateur paie sa propre consommation AI/stockage via son compte, les dépassements
vont directement à Puter, anti-abus inclus. Repères de prix vérifiés : Browserbase
**$20 / $99 par mois** ([Omid Saffari](https://omidsaffari.com/blog/best-browsers-for-ai-agents), 2026-11-16),
Simular Sai **$50 / $500 par mois** ([Simular](https://www.simular.ai/alternatives/browserbase-alternatives), 2026-12-01),
Windows 365 for Agents **$0,40/h**, Agent 365 **$15/user/mois**,
`agent-audit-logger-mcp` **£199/mois** pour attestations signées.

**Détournement** : ne pas vendre « un agent de plus » (marché saturé, WAA
19,5 % vs 74,5 % humain : [arXiv:2409.08264](https://hypepaper.app/papers/1ceaab05-3db7-45fc-8d7a-14f744518958), 2024-09-12 ;
WindowsWorld <21 % sur tâches multi-apps : [ACL 2026](https://aclanthology.org/2026.findings-acl.750.pdf), 2026-07)
mais **le coffre-fort à preuves + le relais signé** : abonnement d'attestation
d'audit (≤ £199/mo payable par des PME), et relais User-Pays pour les clients
qui ne veulent pas ouvrir de port ni payer l'infrastructure du éditeur.
Détail de sécurité immédiat : `cloudflared --allowed-mail` (depuis v2026.9.2,
annoncé 2026-10-02) ajoute un **OTP email** devant un quick tunnel, mais avec
**200 requêtes en vol max, pas de SSE, pas de SLA**
([Pinggy](https://pinggy.io/blog/best_cloudflare_tunnel_alternatives/), 2026-11-18) →
jamais de webhook de paiement dessus ; bascule `frp`/Pinggy $2,50/mois.

**Preuve** : modèles et tarifs sourcés datés, **aucun test de paiement réel** →
pistes mesurables en 48 h dans [`ARGENT.md`](ARGENT.md).
