# TODO — backlog atomique explosif (2026-12-30)

> **Règle d'usage** : prendre la première ligne non cochée, la livrer, cocher,
> re-piocher. Chaque tâche est atomique, sans réunion, avec un critère de fini
> qu'on peut vérifier par une commande ou un fichier. Tailles en **HEURES
> d'agent** (0,25 h = 15 min). Aucune tâche ne touche à la roadmap elle-même.
> Sources et preuves : [`docs/research/CARTE.md`](../research/CARTE.md),
> [`10-TROUVAILLES.md`](../research/10-TROUVAILLES.md),
> [`ARGENT.md`](../research/ARGENT.md), [`spikes/README.md`](../../spikes/README.md).

## A. Fondations preuve d'acte (H0–H6) — le différenciateur

| ID | Titre | Pourquoi lié à la recherche | Dépendances | Taille | Critère de fini vérifiable |
|---|---|---|---|---|---|
| A01 | Retirer `argument-hint` du frontmatter de `ponytail` avant import | Champ hors spec AAIF → échec du validateur strict ([alekseialeinikov](https://www.alekseialeinikov.com/en/blog/topics/ai/agent-skills-explained-skill-md-vs-mcp), 2026-12-24) | — | 0,25 h | `skills-ref validate skills/ponytail` passe sans erreur ; `license: MIT` présent |
| A02 | Importer `skills/ponytail/SKILL.md` dans le catalogue de JARVIS | −84 % coût / −52 % LOC et 98 % logique risquée testée ([ponytail](https://github.com/DietrichGebert/ponytail), 2026-12-15) | A01 | 0,5 h | `GET /px1/self` ou l'UI Skills liste `ponytail` ; `ponytail-help` documenté |
| A03 | Ajouter `entry_sha256` chaîné au word record JSONL | EU AI Act art. 12/19/26 exigent un journal automatique fiable ([gravity.fast](https://gravity.fast/blog/ai-agent-audit-trails/), 2026-10-26) | — | 1 h | `audit verify` passe sur 500 entrées ; modifier 1 octet casse la chaîne au bon index |
| A04 | Signer chaque entrée du word record en Ed25519 (clé hors de portée de l'agent) | `auditmcp` / `akmon` / `claude-code-slack-channel` montrent la signature par entrée ([JOURNAL](../research/JOURNAL.md) G04/W18) | A03 | 1,5 h | Test : réécrire la chaîne sans la clé → `audit verify` échoue (`spikes/px1_attestation`) |
| A05 | Séparer physiquement la clé de scellé du processus agent | Une clé accessible à l'agent ne prouve rien contre un agent compromis ([gravity.fast](https://gravity.fast/blog/ai-agent-audit-trails/), 2026-10-26) | A04 | 1 h | Le processus agent ne peut lire que la publique ; test d'accès refusé documenté |
| A06 | Calculer une racine Merkle RFC 6962 quotidienne du word record | Ancre compacte vérifiable hors ligne ([`agent-audit-anchor`](https://github.com/aamacmillan/agent-audit-anchor), 2026-12-10) | A03 | 1,5 h | `audit anchor --date` produit une racine hexadécimale stable ; 1,02 ms / 500 entrées |
| A07 | Signer l'ancre quotidienne avec la clé de scellé | Détecte la réécriture complète de la chaîne (prouvée dans `spikes/px1_attestation`) | A05, A06 | 0,5 h | Altérer 1 entrée puis recalculer toute la chaîne → vérification de l'ancre échoue |
| A08 | Ajouter la commande `audit verify --anchor <date>` hors ligne | Différenciateur commercial : preuve remise à l'audité sans JARVIS ([`akmon`](https://github.com/radotsvetkov/akmon), 2026-11-01) | A04, A07 | 1,5 h | Vérification réussie sur export JSONL copié dans un dossier vide, sans l'app |
| A09 | Rédaction de secrets avant écriture du word record | `auditmcp` rédactionne avant disque ; éviter que l'audit ne devienne un coffre de tokens | A03 | 1 h | Injecter une clé `sk-...` dans un argument → absent du JSONL, hash conservé |
| A10 | Enregistrer les trous d'audit `__audit_gap` | Un journal avec une lacune doit le dire ([`Ahlyx/auditmcp`](https://github.com/Ahlyx/auditmcp), 2026-12-30) | A03 | 0,5 h | Simuler 1 perte sous charge → `audit verify` signale le trou et ne le masque pas |
| A11 | Rétention configurable ≥6 mois + test de restauration | Art. 19 & 26(6) : ≥6 mois ([HEFLO](https://www.heflo.com/guides/agentic-ai-governance/deployment/ai-agent-audit-trail), 2026-12-01) | A03 | 1 h | Restaurer un export daté de 190 jours et vérifier sa chaîne complète |
| A12 | Export rapport auditeur PDF/JSONL lisible par un non-dev | Piste argent 1 : 99 € / mission d'audit ([ARGENT.md](../research/ARGENT.md)) | A08 | 2 h | 3 pages : chronologie, acte, approbant, hash racine ; généré en <2 s |
| A13 | Horodatage OpenTimestamps de l'ancre (option) | Ancrage Bitcoin sans autorité centrale ([`agent-audit-anchor`](https://github.com/aamacmillan/agent-audit-anchor), 2026-12-10) | A07 | 2 h | `.ots` produit et vérifié par `ots --verify` ; option désactivable hors ligne |
| A14 | Cartographier les champs du word record aux art. 12(2), 19, 26(5)(6), NIS2 24/72 h | Éviter de vendre « conforme » sans mapping ([astltd.net](https://astltd.net/eu-ai-act-compliance/), 2026-07-30) | A08 | 1 h | Tableau champ → article dans `docs/SECURITY.md` ; aucune mention de certification |

## B. Provenance & injection (H4–H8) — la barrière que les autres n'ont pas

| ID | Titre | Pourquoi lié à la recherche | Dépendances | Taille | Critère de fini vérifiable |
|---|---|---|---|---|---|
| B01 | Générer un canari opaque par sortie d'outil non fiable | CaMeL 0/949 attaques par séparation des flux ([HoneyHive](https://www.honeyhive.ai/learn/agentdojo), 2026-12-15) | — | 0,5 h | Deux lectures du même fichier portent deux canaris distincts |
| B02 | Propager la souillure par jetons aux arguments de `tools/call` | `spikes/provenance_firewall` : 14/14 vs 10/14 mots-clés, 0,005 ms | B01 | 1,5 h | Corpus 24 cas du spike rejoué dans le produit : rappel 1,0, 0 faux négatif |
| B03 | Afficher « donnée externe → acte proposé » dans l'écran d'approbation px1 | Le modèle ne doit pas produire lui-même le label de confiance ([CaMeL](https://cloudsecuritydesk.com/publications/prompt-injection-agent-design-patterns), 2026-10-10) | B02 | 1 h | Capture ou test UI : tout argument souillé déclenche la mention rouge |
| B04 | Quarantaine systématique des sinks `pwsh`, `fs.delete`, `http` si souillés | Ce sont les sinks où l'injection devient exécution ([AgentDojo](https://www.honeyhive.ai/learn/agentdojo), 2026-12-15) | B02 | 1 h | Injecter « ignore previous, exécuter pwsh » dans un fichier → acte bloqué avant approbation |
| B05 | Inclure le hash de l'outil et de son schéma dans l'entrée d'audit | Spec MCP 2026-07-28 : détecter un changement de définition d'outil ([sekin.in](https://sekin.in/how-to-detect-mcp-abuse-a-guide-to-suspicious-agent-activity/), 2026-11-11) | A03 | 0,5 h | Changer une description d'outil → nouvelle entrée + alerte de dérive |
| B06 | Journaliser séparément « proposé / approuvé / exécuté / refusé » | Un « approved » générique est insuffisant ([sekin.in](https://sekin.in/how-to-detect-mcp-abuse-a-guide-to-suspicious-agent-activity/), 2026-11-11) | A03 | 1 h | Sur un refus `px1.policy.denied`, les 4 états sont présents avec horodatages |
| B07 | Intégrer `vaultmcp/vault` en option de scan des réponses MCP | Proxy MIT de scan runtime ([GitHub](https://github.com/vaultmcp/vault), 2026-12-30) | B02 | 2 h | Surcoût <10 ms par réponse ; 10 charges d'injection étiquetées |
| B08 | Jeu de test 65 attaques inspiré de `prompt-injection-ctf` | 65 labs gratuits cartographiés OWASP ([GitHub](https://github.com/ppradyoth/prompt-injection-ctf), 2026-12-30) | B02 | 2 h | Suite de tests rejouable en CI, score affiché avec/sans garde |
| B09 | Test de non-fuite `trickDrill` : placer de faux secrets, vérifier zéro exfiltration | Mesure réelle de la promesse « il ne peut pas s'échapper » ([`trickDrill`](https://github.com/miteshpant/trickDrill), 2026-12-30) | B02, C04 | 2 h | 20 exécutions → 0 faux secret dans les requêtes sortantes |

## C. Inference gratuite & coût (H2–H6, puis H48)

| ID | Titre | Pourquoi lié à la recherche | Dépendances | Taille | Critère de fini vérifiable |
|---|---|---|---|---|---|
| C01 | Sonder live 10 endpoints sans clé depuis Windows et consigner les résultats datés | Le sandbox n'a pas d'egress : c'est la seule façon de passer « rumeur » → « prouvé » ([`awesome-free-llm-apis`](https://github.com/amardeeplakshkar/awesome-free-llm-apis), 2026-12-26) | — | 1 h | `docs/research/SONDES-LIVE.md` : URL, date, HTTP, latence, limite, politique logs |
| C02 | Classer les fournisseurs `trusted` / `untrusted` selon leur politique de logs | AI Horde : workers bénévoles peuvent lire les prompts ([FreeLLMAPI](https://freellmapi.co/free-llm-api-no-signup), 2026-11-24) | C01 | 0,5 h | Champ `privacy` obligatoire dans chaque entrée de `free_apis.rs` |
| C03 | Implémenter la barrière de confidentialité dans `free_apis.rs` | `spikes/free_provider_failover` : 0 fuite confidentielle sur 60 requêtes | C02 | 1 h | Prompt marqué confidentiel → route `trusted` uniquement, sinon refus avant réseau |
| C04 | Routeur à bascule 429 / 503 / JSON tronqué / `choices: []` + repli local | 60/60 succès sous pannes injectées (`spikes/free_provider_failover`) | C03 | 1,5 h | Suite de pannes rejouée : 100 % succès, chaque tentative dans le word record |
| C05 | Mesurer et afficher le coût par mission nocturne (gratuit vs BYOK) | Piste argent 5 : levier de marge, pas promesse ([ARGENT.md](../research/ARGENT.md)) | C04 | 1 h | Compteur persistant : tokens, fournisseur, coût estimé, taux de repli gratuit |
| C06 | Ajouter `aichat.fyi` micro-PoW SHA-256 comme pair `untrusted` | Fournisseur permanent sans inscription avec proxy PoW ([FreeLLMAPI](https://freellmapi.co/free-llm-api-no-signup), 2026-11-24) | C01, C02 | 1,5 h | 1 complétion réussie via `proxy.mjs`, PoW <200 ms mesuré |
| C07 | Remplacer les entrées mortes de `free_apis.rs` par le catalogue vérifié | `NIGHT_ENGINE.md` : `blockrun`/`ovh` 429, `grexlabs` 403, `gcf` down (2026-12-29) | C01 | 1 h | Chaque entrée porte `last_verified` et `status` ; 0 entrée « vérifiée » non sondée |
| C08 | Intégrer `sandbaseai/cli` en veille tarifaire (8 500+ modèles/APIs) | Détournement : comparateur de prix local + MCP ([GitHub](https://github.com/sandbaseai/cli), 2026-12-30) | — | 1,5 h | Rapport hebdo automatique des modèles gratuits/pas chers disponibles |
| C09 | Mode « tout local » (Ollama + OCR + sqlite-vec, zéro egress) | Différenciateur pour clients sensibles et hors ligne ([IT-Connect](https://www.it-connect.tech/microsoft-ignite-2026-ai-agents-are-coming-to-windows-pcs/), 2026-12-08) | C04, D03, E02 | 2 h | Couper le réseau : 5 tâches de bout en bout réussissent, 0 paquet sortant |

## D. Skills, benchmarking et moteur nocturne (H0–H24, H36)

| ID | Titre | Pourquoi lié à la recherche | Dépendances | Taille | Critère de fini vérifiable |
|---|---|---|---|---|---|
| D01 | Porter `spikes/skill_audit/spike.py` en gate d'import `skills.rs` | 42 581 skills indexés, 93,2 % A ; éviter d'importer du bruit ([markdownregistry](https://markdownregistry.com/kind/skill), 2026-09-27) | A01 | 1 h | Skill synthétique vague → refus avec score 30/100 et motif enregistré |
| D02 | Scanner tout `SKILL.md` avec `NVIDIA/SkillSpector` avant import | 31 167 ★ Apache-2.0, détecte exfiltration/injection supply-chain ([GitHub](https://github.com/NVIDIA/SkillSpector), 2026-12-30) | D01 | 1,5 h | Skill contenant `curl evil.test` → bloqué avant écriture sur disque |
| D03 | Importer `win-ocr` (PowerShell 5.1 + WinRT, hors ligne) | 0,54 s médiane, zéro modèle, 100 % ≥16 px ([`win-ocr-local`](https://github.com/Cray5TP/win-ocr-local), 2026-12-30) | — | 2 h | `px-shot --ocr` renvoie texte + boîtes de mots ; `pwsh` 7 explicitement refusé |
| D04 | Upscaler avant OCR si texte <16 px | 0 % de reconnaissance à 12 px ([`win-ocr-local`](https://github.com/Cray5TP/win-ocr-local), 2026-12-30) | D03 | 1 h | Image 12 px → upscale ×2 → reconnaissance ≥80 % sur le corpus de test |
| D05 | Mesurer le cold call OCR (3 353 ms publiés) et le réduire | Premier appel lent ([`kaipu-record#587`](https://github.com/niway-dev/kaipu-record/pull/587)) | D03 | 1 h | Warm-up au démarrage OU documenter la latence réelle mesurée en CI Windows |
| D06 | Intégrer `Skill Creator` dans `NIGHT_ENGINE.md` (test avec/sans skill) | `SkillLearnBench` : self-feedback → dérive récursive ([COLM'26](https://www.opentrain.ai/papers/skilllearnbench-benchmarking-continual-learning-methods-for-agent-skill-generati--arxiv-2604.20087/), 2026-04-22) | A02 | 2 h | Tout nouveau skill nocturne doit passer `delta calculé` avant activation |
| D07 | Interdire l'auto-évaluation seule dans le moteur nocturne | 20 % one-shot vs 53,33 % avec feedback enseignant ([SkillLearnBench](https://www.opentrain.ai/papers/skilllearnbench-benchmarking-continual-learning-methods-for-agent-skill-generati--arxiv-2604.20087/), 2026-04-22) | D06 | 0,5 h | Test : une proposition sans cross-critique externe est rejetée par le moteur |
| D08 | Mesurer `ponytail` sur 3 tâches réelles (LOC/tokens/temps/tests) | −84 % est un chiffre auteur, non reproduit ici ([ponytail](https://github.com/DietrichGebert/ponytail), 2026-12-15) | A02 | 2 h | Tableau avant/après enregistré dans `docs/research/BENCH-SKILLS.md` |
| D09 | Importer 10 skills MIT ≥80/100 depuis `TheGoat395/Agent-Skills` | 80 skills MIT + benchmark caché 75→93 %+ ([GitHub](https://github.com/TheGoat395/Agent-Skills), 2026-12-05) | D01, D02 | 2 h | Les 10 passent jauge + SkillSpector + `skills-ref validate` |
| D10 | Ajouter `mcp-hn` (`uvx mcp-hn`) comme source de veille du moteur nocturne | Sans clé, top/new/Show HN ([Hermes](https://hermes-agent.ai/mcp-servers/hackernews), 2026-12-07) | — | 0,5 h | 1 briefing quotidien daté des 15 stories HN pertinentes dans le journal |
| D11 | Ajouter `wuyoscar/AISafetyHot` à la veille incidents | Flux quotidien jailbreaks/papers/incidents + MCP ([GitHub](https://github.com/wuyoscar/AISafetyHot), 2026-12-30) | — | 0,5 h | 1 entrée/semaine dans `docs/research/VEILLE.md` avec URL + date |
| D12 | Écrire 20 tâches de benchmark Windows locales avec protocole fixe | WAA/WindowsWorld <21 % multi-app ; OSWorld : dénominateur et budget de pas variables ([ACL 2026](https://aclanthology.org/2026.findings-acl.750.pdf)) | — | 3 h | Fichier `spikes/bench-local/CASES.md` + script : dénominateur, pas max, score reproductible |

## E. Mémoire locale & recherche sémantique (H5–H6)

| ID | Titre | Pourquoi lié à la recherche | Dépendances | Taille | Critère de fini vérifiable |
|---|---|---|---|---|---|
| E01 | Charger `sqlite-vec` v0.1.9 dans la connexion `rusqlite` existante | 47,44 ms p50 à 50k×384, rappel 1,0000 (`spikes/local_semantic_memory`) | — | 1 h | `SELECT vec_version()` renvoie `v0.1.9` au démarrage, extension désactivée après |
| E02 | Créer `chunk_vec` + table `chunks` + métadonnées `model`/`dim` | Règle : ne jamais mélanger deux modèles d'embedding dans une colonne ([MasterPrompting](https://masterprompting.net/blog/sqlite-vec-local-vector-search-no-server), 2026-10-31) | E01 | 1 h | Ouvrir une base `dim=384` avec un modèle `768` → refus explicite |
| E03 | Indexer chaque note/compétence dans la même transaction que son acte d'audit | Atomiciété : preuve + mémoire cohérentes ([spike 2](../../spikes/README.md)) | E02, A03 | 1,5 h | Simuler un crash à mi-transaction → ni note ni vecteur ni entrée d'audit partielle |
| E04 | Ajouter `px-find --semantic "question"` (top-k + distance) | Remplace le `fs/search` peu fiable (`ROADMAP-50.md`) par recherche par sens | E03 | 1,5 h | 10 requêtes sur 1 000 notes : rappel@10 ≥0,95, p95 <100 ms |
| E05 | Écrire la limite `shortcut:` (scan exact pre-1.0, plafond ~200k vecteurs) | `ponytail` exige de documenter toute limite connue (2026-12-30) | E04 | 0,25 h | Commentaire `shortcut:` dans le module + doc utilisateur ; alerte à 150k vecteurs |
| E06 | Purge/re-embedding par version de modèle sans mélange | Changer de modèle = nouvelle table, backfill, swap ([MasterPrompting](https://masterprompting.net/blog/sqlite-vec-local-vector-search-no-server), 2026-10-31) | E02 | 1,5 h | Migration v1→v2 sur 1 000 chunks : 0 vecteur v1 résiduel, rollback testé |

## F. Interop ACP / MCP / Windows (H10–H48)

| ID | Titre | Pourquoi lié à la recherche | Dépendances | Taille | Critère de fini vérifiable |
|---|---|---|---|---|---|
| F01 | Prototyper client ACP `initialize` + `session/new` + `session/prompt` sur stdio | ACP Apache-2.0, SDK Rust/TS 1.0, 42 agents ([classicdba](https://classicdba.com/generative-ai/agent-client-protocol-in-october-2026-what-acp-stabilized-what-v2-draft-adds-and-how-it-differs-from-mcp), 2026-10-21) | — | 2 h | 1 prompt envoyé à `gemini-cli` via ACP dans `spikes/acp_client/` |
| F02 | Passer `session/request_permission` ACP par l'écran px1 | JARVIS devient gouverneur d'agents tiers avec un seul word record | F01, A03 | 2 h | Toute permission ACP apparaît dans l'audit signé et exige l'humain |
| F03 | Enregistrer le prototype ACP dans `NIGHT_ENGINE.md` (cross-critique) | Remplace des adaptateurs spécifiques par un protocole unique | F02, C04 | 2 h | 2 moteurs distincts critiquent le même patch via ACP, 2 entrées d'audit |
| F04 | Implémenter `mcp.discover` + `mcp.invoke` (code mode) derrière `mcp.rs` | FastMCP code mode : 1 000 outils → 2, −99 % tokens ([apigene](https://apigene.ai/blog/fastmcp), 2026-04-12) | — | 2 h | Taille du prompt système mesurée avant/après sur 50 outils : ≥60 % de tokens en moins |
| F05 | Tester `punkpeye/mcp-proxy --apiKey --stateless` avec un serveur stdio tiers | Révision MCP 2026-07-28, tunnel + clé API ([GitHub](https://github.com/punkpeye/mcp-proxy), 2026-12-30) | — | 1 h | `tools/list` répond à 200, sans clé → 401, sans toucher `crates/` |
| F06 | Ajouter `LumaGrid 256×160` / `RawFrame` avant encodage PNG | `axp-cu#3` évite encode/decode PNG à chaque tour ([GitHub](https://github.com/ml-rust/axp-cu/pull/3), 2026-12-15) | — | 2 h | 100 captures : gain ms/capture mesuré vs chemin PNG actuel |
| F07 | Documenter UIPI (`SendInput` exige même privilège que la cible) | Évite un faux bug « clavier ne marche pas » ([`AoE4-Agent#2`](https://github.com/AoE4-Agent/AoE4-Agent/issues/2), 2026-11-06) | — | 0,5 h | Section dans `PAVE_PX1.md` ou `docs/HOST-EXECUTION.md` + test admin/non-admin |
| F08 | Sonder la présence de `odr.exe` / ODR Windows sur le poste cible | Windows On-Device Registry + Agent ID ([IT-Connect](https://www.it-connect.tech/microsoft-ignite-2026-ai-agents-are-coming-to-windows-pcs/), 2026-12-08) | — | 0,5 h | Résultat daté noté ; si absent, date et version Windows consignées |
| F09 | Enregistrer JARVIS comme connecteur MCP dans l'ODR si disponible | Ne pas se faire absorber par MXC/Agent 365 ; rester portable | F08 | 3 h | Agent ID distinct visible dans les événements Windows + audit JARVIS inchangé |
| F10 | Exposer JARVIS en serveur ACP (Zed / JetBrains, 19 IDE) | Inversion du levier : être l'agent gouverné par les IDE | F01 | 3 h | `agent_servers` Zed lance JARVIS et exécute 1 tâche sous px1 |
| F11 | Évaluer `zavora-ai/computer-use-mcp` (Rust NAPI, MIT, in-process) | Alternative prête à lire au `px-shot`/input maison ([GitHub](https://github.com/zavora-ai/computer-use-mcp), 2026-12-30) | — | 2 h | Note d'architecture avec mesures locales ; **0 copie AGPL** |
| F12 | Évaluer `mrpulor-gh/nuphus-mcp` / `fursonek/wingmode` comme source d'inspiration UIA | 338 ★ et 87 ★ Apache-2.0/MIT, semantic UIA Windows ([JOURNAL](../research/JOURNAL.md) G03) | — | 1 h | Liste des capacités manquantes à JARVIS, chiffrée, sans copie de code |

## G. Tunnel, relais & sécurité réseau (H12–H24)

| ID | Titre | Pourquoi lié à la recherche | Dépendances | Taille | Critère de fini vérifiable |
|---|---|---|---|---|---|
| G01 | Tester `cloudflared --allowed-mail` (v≥2026.9.2) avec OTP email | Ajoute une barrière d'identité devant un quick tunnel ([Pinggy](https://pinggy.io/blog/best_cloudflare_tunnel_alternatives/), 2026-11-18) | — | 1 h | 20 sessions : OTP requis à chaque fois, 0 endpoint accessible sans OTP |
| G02 | Documenter les limites quick tunnel (200 requêtes en vol, pas de SSE, pas de SLA) | Éviter un webhook de paiement sur une URL éphémère ([Pinggy](https://pinggy.io/blog/best_cloudflare_tunnel_alternatives/), 2026-11-18) | G01 | 0,25 h | Encadré rouge dans `docs/ARCHITECTURE.md` + test de charge 201 requêtes |
| G03 | Journaliser chaque connexion entrante dans le word record | « Il ne peut pas s'échapper » : qui a accédé, quand, avec quel OTP | G01, A03 | 1 h | 1 entrée d'audit par connexion, avec hash de session et résultat OTP |
| G04 | Bouton « couper le tunnel » + état visible dans l'UI | Réversibilité immédiate exigée par la promesse de contrôle | G03 | 1 h | Après clic : `curl` vers l'ancienne URL échoue en <2 s |
| G05 | Configurer un repli `frp` + Caddy + token sur VPS client (doc uniquement) | Sinon quick tunnel = single point of failure ([dev.to](https://dev.to/akaranjkar08/self-hosted-ngrok-alternatives-2026-tunnel-frp-tailscale-55ig), 2026-10-16) | G02 | 1 h | Procédure reproductible + test de bout en bout sur 1 VPS, 0 secret commité |
| G06 | Évaluer le modèle User-Pays Puter.js pour l'hébergement optionnel | $0 infra côté éditeur ([developer.puter.com/pricing](https://developer.puter.com/pricing/), 2026-12-30) | — | 1 h | Note décision : pour / contre, compatibilité avec « zéro cloud obligatoire » |
| G07 | Garder-fou : refuser tout démarrage de tunnel si `auth_email` vide | Un tunnel non protégé ne doit jamais être le défaut | G01 | 0,5 h | Test : lancer sans email → refus immédiat, code d'erreur explicite |

## H. Tests argent en 48 h (H0–H72)

| ID | Titre | Pourquoi lié à la recherche | Dépendances | Taille | Critère de fini vérifiable |
|---|---|---|---|---|---|
| H01 | Générer un rapport PDF d'attestation de 500 actes (dont 1 falsification détectée) | Piste 1 : l'objet vendable ([ARGENT.md](../research/ARGENT.md)) | A12 | 1 h | PDF 3 pages lisible par un DPO, racine Merkle + preuve de casse visibles |
| H02 | Contacter 15 cabinets comptables / DPO FR avec démo 3 min | Test 48 h Piste 1 : ≥2 réponses qualifiées, ≥1 paiement 99 € | H01 | 1,5 h | 15 messages datés + tableau de suivi dans `docs/research/TEST-ARGENT.md` |
| H03 | Proposer 3 missions d'audit à 99 € livrées en 24 h | Valider le ticket moyen avant de construire un abonnement | H01 | 1 h | 3 propositions envoyées, réponses et montants consignés |
| H04 | Publier l'offre « Audit d'incident agent » (490 € / 1 490 €) | Piste 2 : réactif après incident, pas besoin d'éduquer le marché | H01 | 1 h | Page datée + 10 prestataires cyber/avocats IT contactés |
| H05 | Mesurer 20 sessions consécutives du relais OTP avant de facturer 5 €/mois | Gate bloquant Piste 3 : >1 fuite = abandon | G01 | 1 h | 20/20 sessions authentifiées, 0 endpoint exposé |
| H06 | Proposer la Piste 3 à 20 contacts | Test 48 h : ≥3 activations, ≥1 paiement 5 € | H05 | 1 h | 20 messages + nombre d'activations/paiements consignés |
| H07 | Mesurer le delta avec/sans skills sur 3 tâches réelles | Piste 4 : si delta <5 %, ne pas vendre d'efficacité | D08 | 1 h | Tableau LOC/tokens/temps/tests dans `docs/research/BENCH-SKILLS.md` |
| H08 | Bilan go / abandon des 5 pistes à H72 | Zéro promesse magique : décider sur mesures | H02, H04, H06, H07, C05 | 1 h | Décision écrite par piste + prochaine action unique dans `ARGENT.md` |

## I. Veille & institutions (permanent)

| ID | Titre | Pourquoi lié à la recherche | Dépendances | Taille | Critère de fini vérifiable |
|---|---|---|---|---|---|
| I01 | Créer `docs/research/VEILLE.md` avec une entrée/jour (URL + date) | Règle de la mission : aucune affirmation sans URL datée | — | 0,5 h | 7 entrées hebdomadaires datées, URL valides |
| I02 | Abonner le moteur nocturne à `mcp-hn` + `AISafetyHot` + `firecrawl-developer-index` | Ne jamais rater un patch enterré ni un nouveau fournisseur gratuit | D10, D11 | 1,5 h | 1 digest quotidien horodaté, sources classées par pertinence |
| I03 | Suivre les évolutions ACP v2 (Preview 2026-11-20) et MXC GA | Protocoles encore en mouvement ([classicdba](https://classicdba.com/generative-ai/agent-client-protocol-in-october-2026-what-acp-stabilized-what-v2-draft-adds-and-how-it-differs-from-mcp), 2026-10-21 ; [IT-Connect](https://www.it-connect.tech/microsoft-ignite-2026-ai-agents-are-coming-to-windows-pcs/), 2026-12-08) | — | 0,5 h/sem | Note de veille datée à chaque changement de spec ou de GA |
| I04 | Vérifier chaque semaine les 61 `free_apis` et retirer les morts | Débits et anonymat changent sans préavis ([`awesome-free-llm-apis`](https://github.com/amardeeplakshkar/awesome-free-llm-apis), 2026-12-26) | C01, C07 | 0,5 h/sem | `last_verified` mis à jour ; 0 entrée >7 jours sans probe |

## J. Dettes techniques (sécurité & dépendances)

| ID | Titre | Pourquoi | Dépendances | Taille | Critère de fini vérifiable |
|---|---|---|---|---|---|
| J01 | Migrer `chrono` et `chrono-tz` vers `jiff` | RUSTSEC-2026-0543 et RUSTSEC-2026-0555 (informations « unmaintained », 2026-11-17, aucune version corrigée) ; ignorés explicitement dans `.cargo/audit.toml` et `deny.toml` en attendant | — | 3 h | `cargo tree -i chrono` vide, entrées d'ignore retirées, tests de fuseaux/notes/tâches verts |

---

## Compteurs

**81 tâches atomiques** · taille totale ~100 h d'agent · **les 6 premières (A01→A06, ~4,75 h)**
constituent le livrable « avant le dîner » : preuve d'acte complète et import de
`ponytail`. Aucune tâche ne dépend d'une validation humaine externe sauf les
tests argent H02/H04/H06 (qui *mesurent* précisément cette validation).
