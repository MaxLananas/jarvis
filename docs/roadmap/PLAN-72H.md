# Roadmap en HEURES et JOURS — 2026-12-30

> Chaque ligne est une action concrète qui commence dès qu'on la lit. Pas de
> trimestre, pas d'exploration sans livrable, pas de dépendance à une réunion. Les 4 agents qui
> codent `crates/` et `desktop/` en parallèle sont les destinataires naturels
> des chantiers marqués **[PRODUIT]** ; ce document ne modifie aucun de leurs
> fichiers.

Légende : **[PRODUIT]** = à porter par les agents produit · **[RECHERCHE]** = à
exécuter sur le poste Windows (sondes live) · **[ARGENT]** = test terrain ·
preuve = fichier/spike déjà livré.

---

## MAINTENANT — les 2 à 6 prochaines heures

| Heures | Action concrète | Pourquoi / preuve |
|---|---|---|
| H0–H0,5 | **[PRODUIT]** Copier `skills/ponytail/SKILL.md` ([MIT](https://raw.githubusercontent.com/DietrichGebert/ponytail/main/skills/ponytail/SKILL.md), 2026-12-30) dans le dossier `skills/` de JARVIS **sans la ligne `argument-hint`** ; vérifier qu'il apparaît dans le catalogue (`CATALOGUE_MAX=40`, `skills.rs`). | −84 % coût / −52 % LOC annoncés ; jauge 100/100 (`spikes/skill_audit`) ; champ hors spec AAIF à retirer |
| H0,5–H1 | **[PRODUIT]** Intégrer l'assert de `spikes/px1_attestation/spike.py` dans le word record : `entry_sha256` chaîné + signature Ed25519 par entrée (clé **hors de portée de l'agent**) + vérification `audit verify` hors ligne. | 0,14 ms/entrée, falsification détectée ; EU AI Act art. 12/19/26 |
| H1–H2 | **[PRODUIT]** Daily **ancre Merkle RFC 6962** du word record signée par une clé de scellé distincte, exportable en JSONL + `openssl verify`-like. Inspiration `agent-audit-anchor`, `akmon`, `auditmcp`. | 1,02 ms / 500 entrées ; résiste même à un attaquant qui réécrit la chaîne |
| H2–H3 | **[RECHERCHE]** Sonder en direct **10 endpoints** du catalogue obscur depuis le poste Windows : AI Horde `0000000000`, OVHcloud anonyme, Kilo `:free`, `aichat.fyi` (PoW), Pollinations, + `/v1/models`. Noter date, latence, code HTTP, taille prompt max, politique de logs. | Le spike `free_provider_failover` prouve le routeur mais **pas** la joignabilité live (egress sandbox bloqué) |
| H3–H4 | **[PRODUIT]** Ajouter la **barrière de confidentialité** au routeur `free_apis.rs` : `confidentiel → OVHcloud anonyme / Ollama local uniquement` ; toute tentative (429, 503, JSON cassé) écrite dans le word record. | 0 fuite sur 60 requêtes (`spikes/free_provider_failover`) ; AI Horde = workers bénévoles |
| H4–H5 | **[PRODUIT]** Marquer les sorties d'outils avec un **canari opaque** et propager la souillure par jetons jusqu'aux arguments de `tools/call` ; si souillé, l'écran d'approbation affiche « **donnée externe → acte proposé** » en rouge. | 14/14 injections vs 10/14 mots-clés, 0,005 ms (`spikes/provenance_firewall`), CaMeL 0/949 |
| H5–H6 | **[PRODUIT]** Charger l'extension C `sqlite-vec` v0.1.9 dans la connexion `rusqlite` existante (`CREATE VIRTUAL TABLE chunk_vec USING vec0(...)`) + table de métadonnées `model`/`dim` ; **refuser d'ouvrir** une base dont la dimension diffère. | 47,44 ms p50 à 50k×384, rappel 1,0000 (`spikes/local_semantic_memory`) ; `shortcut:` full scan <200k |

---

## AUJOURD'HUI — 2026-12-30 (jusqu'à H12)

| Heures | Action concrète | Pourquoi / preuve |
|---|---|---|
| H6–H7 | **[PRODUIT]** Brancher `spikes/skill_audit/spike.py` en gate d'import : tout `SKILL.md` <80/100 ou licence non MIT/Apache-2.0 est refusé, avec motif écrit dans l'audit. | 42 581 skills indexés, 93,2 % notés A ; `SkillSpector` Apache-2.0 |
| H7–H8 | **[PRODUIT]** Remplacer le prompt unique de `tools/call` par un **jeton de provenance** (`USER` vs `TOOL:<hash>`) dans la ligne d'approbation `px1sig-v1` ; ne jamais laisser le modèle produire lui-même le label. | AgentDojo : la frontière doit être technique, pas une instruction au modèle |
| H8–H9 | **[RECHERCHE]** Mesurer sur le poste Windows `Windows.Media.Ocr` via **PowerShell 5.1** (`pwsh` 7 échoue) : 1920×1080, cold call puis 10 appels chauds, anglais + français, seuil 16 px, upscaling 12 px. | 0,54 s médiane publiée ; cold call 3 353 ms ; 0 % sous 16 px |
| H9–H10 | **[PRODUIT]** Ajouter un outil `px-ocr` (ou mode `px-shot --ocr`) qui appelle ce script et renvoie **texte + boîtes de mots** sans quitter la machine. | Zéro réseau, zéro modèle téléchargé, zéro clé |
| H10–H11 | **[RECHERCHE]** Prototyper un **client ACP minimal** (JSON-RPC 2.0 sur stdio : `initialize`, `session/new`, `session/prompt`, `session/request_permission`) derrière `px1` ; brancher 1 agent (`gemini-cli` ou `opencode`). | ACP Apache-2.0, SDK Rust/TS 1.0, 42 agents / 19 IDE |
| H11–H12 | **[ARGENT]** Exécuter le test 48 h de la **Piste 1** (H0) : générer un rapport d'attestation PDF d'un bloc de 500 actes falsifiés/détectés, contacter 15 cabinets comptables/DPO FR. | ≥2 réponses qualifiées + ≥1 paiement 99 € = go ; 0 = abandon |

---

## DEMAIN — 2026-12-31 (H12 → H24)

| Bloc | Action concrète | Pourquoi / preuve |
|---|---|---|
| H12–H14 | **[RECHERCHE]** Sonder `cloudflared --allowed-mail <email>` (v≥2026.9.2) sur poste Windows : OTP reçu, 20 sessions, latence, comportement derrière proxy, **aucun endpoint non authentifié**. | Gate bloquant de la Piste 3 ; quick tunnel = 200 requêtes en vol, pas de SSE |
| H14–H16 | **[PRODUIT]** Si le gate passe : bouton « Activer l'accès distant » avec **OTP email obligatoire** et journal de chaque connexion ; sinon, désactiver l'option et documenter `frp`+Caddy sur VPS client. | « Il ne peut pas s'échapper » > 5 €/mois |
| H16–H18 | **[PRODUIT]** Remplacer l'énumération de schémas MCP par le **code mode** (`mcp.discover` + `mcp.invoke`) derrière `mcp.rs`, et tester `punkpeye/mcp-proxy --apiKey` pour un serveur stdio tiers. | FastMCP code mode : 1 000 outils → 2, jusqu'à −99 % tokens |
| H18–H20 | **[PRODUIT]** Ajouter `LumaGrid 256×160` / `RawFrame` (inspiration `ml-rust/axp-cu#3`) au chemin de capture avant encodage PNG ; mesurer gain ms/tour sur 100 captures. | Évite encode/decode PNG à chaque tour du moteur nocturne |
| H20–H22 | **[RECHERCHE]** Intégrer `Skill Creator` (`anthropics/skills`, Apache-2.0) dans `NIGHT_ENGINE.md` : **interdire l'auto-évaluation seule**, exiger tests exécutés + cross-critique externe avant tout nouveau skill. | `SkillLearnBench` : self-feedback → dérive récursive ; 20 % → 53,33 % avec retour externe |
| H22–H24 | **[ARGENT]** Lancer le test 48 h de la **Piste 2** : 10 prestataires cyber/avocats IT, échantillon anonymisé du rapport de chronologie d'incident. | ≥2 devis / ≥1 signature à 490 € |

---

## 48–72 H — 2026-12-31 → 2027-01-02 (H24 → H72)

| Bloc | Action concrète | Pourquoi / preuve |
|---|---|---|
| H24–H30 | **[PRODUIT]** Brancher le client ACP sur le **moteur nocturne** : cross-critique multi-moteurs via ACP, chaque appel signé et tracé dans le même word record. | 42 agents ACP, jamais adaptés à la main |
| H30–H36 | **[PRODUIT]** Export **auditeur** : JSONL signé + PDF lisible + commande `audit verify --anchor <date>` fonctionnant **sans JARVIS installé** (`openssl` suffit, `akmon`). | Différenciateur face à `aulite` et Agent 365 : preuve portable |
| H36–H42 | **[RECHERCHE]** Mesurer sur 3 tâches réelles le delta **avec / sans `ponytail` + 10 skills filtrés** (LOC, tokens, temps, tests réussis) ; publier le tableau. | Test 48 h de la Piste 4 ; ponytail −84 % est un chiffre auteur, à répliquer |
| H42–H48 | **[RECHERCHE]** Enregistrer JARVIS comme **connecteur MCP dans l'ODR Windows** (`odr.exe`) si présent sur la machine, et vérifier qu'Agent ID / audit restent distincts. | Windows ODR + Agent ID ; risque d'absorption Microsoft à retourner |
| H48–H56 | **[PRODUIT]** Ajouter un **jeu de 20 cas de non-fuite** (`trickDrill` : placer des faux secrets dans le dossier, vérifier qu'aucun n'atteint un fournisseur externe) en gate CI du moteur nocturne. | Fuite Mistral Vibe / Vimm's Lair ; promesse « il ne peut pas s'échapper » |
| H56–H64 | **[RECHERCHE]** Évaluer `vaultmcp/vault` + `NVIDIA/SkillSpector` (Apache-2.0) comme scanner pré-import des `SKILL.md` et des réponses MCP ; intégrer si le surcoût <10 ms. | 31 167 ★ SkillSpector ; garde-fou supply-chain |
| H64–H72 | **[ARGENT]** Bilan H72 : trancher **go / abandon** sur Pistes 1, 2, 3, 4, 5 avec les métriques mesurées, puis ne garder que les 2 canaux rentables. | Zéro promesse magique : décider sur faits |

---

## CETTE SEMAINE (H72 → H168)

1. **Ancrage OpenTimestamps** quotidien (RFC 6962 → Bitcoin block time,
   [`agent-audit-anchor`](https://github.com/aamacmillan/agent-audit-anchor), 2026-12-10) + vérificateur `openssl` seul.
2. **Rétention 6 mois** vérifiée par test de restauration (EU AI Act art. 19 / 26(6)).
3. **Client ACP complet** : `session/resume`, `session/cancel`, permission requests,
   transport distant dès stabilisation v2 (Preview 2026-11-20).
4. **Serveur ACP** : exposer JARVIS dans Zed / JetBrains (19 IDE) sous px1.
5. **OCR multilingue** : packs `fr-FR`, `en-US`, `es-ES` via `Add-WindowsCapability`,
   avec test de dégradation <16 px.
6. **Veille automatique** : `uvx mcp-hn` + `wuyoscar/AISafetyHot` + `sandbaseai/cli`
   (8 500+ modèles/prix) branchés sur le moteur nocturne, avec `firecrawl-developer-index`
   pour ne jamais rater un patch enterré.
7. **Benchmark interne** : 20 tâches WindowsWorld-like locales, **avant/après**
   chaque release, avec protocole de score explicite (dénominateur + budget de pas
   fixes, leçon d'OSWorld-Verified).
8. **Durcissement UIPI / MSVC** : documenter l'égalité de privilèges `SendInput`
   et le `vcvars64.bat` manquant (`PAVE_PX1.md`, `ROADMAP-50.md`).
9. **Rapport de conformité** : cartographier word record → art. 12(2)(a)(b)(c),
   19, 26(5)(6), NIS2 24 h/72 h, sans jamais prétendre à une certification.

---

## Page finale — LE PLAN DES 72 PROCHAINES HEURES

**H0–H6 (fondations, zéro dépendance externe)** : `ponytail` sans `argument-hint` →
chaîne de hashes + signature Ed25519 par entrée + ancre Merkle → sondage live de
10 fournisseurs gratuits → barrière de confidentialité → canari de provenance sur
les arguments → `sqlite-vec` dans le SQLite existant.

**H6–H24 (aptitudes nouvelles + premier test argent)** : gate `skill_audit` →
label de provenance dans l'écran d'approbation → OCR WinRT hors ligne (`px-ocr`)
→ prototype client ACP → test 48 h Piste 1 (15 DPO/comptables, 1 paiement visé) ;
dès H12, gate `--allowed-mail` du relais distant.

**H24–H72 (levier et décision)** : ACP sur le moteur nocturne → export auditeur
vérifiable sans JARVIS → benchmark avec/sans skills → ouverture ODR Windows →
20 cas de non-fuite `trickDrill` → scan `SkillSpector`/`vaultmcp` → **bilan go /
abandon des 5 pistes argent à H72**.

**Les 3 règles qui ne bougent pas** : (1) jamais couper validation, sécurité,
approbation humaine (`ponytail`) ; (2) jamais envoyer un prompt confidentiel à un
fournisseur bénévole ni brancher un paiement sur un quick tunnel ; (3) toute
affirmation de gain se mesure, sinon elle reste une rumeur.

→ Voir aussi la page **[Les 10 trouvailles qui changent tout](../research/10-TROUVAILLES.md)**
et le **[backlog atomique TODO.md](TODO.md)**.
