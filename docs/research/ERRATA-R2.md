# ERRATA-R2 — ce que le round 1 a affirmé trop vite

Ligne par ligne. Statut : **CORRIGÉ** (la sonde R2 contredit ou précise) · **INVALIDÉ** (on ne peut pas le garder) · **NON VÉRIFIÉ** (aucune sonde datée ; retiré du verdict) · **CONFIRMÉ** (sonde R2 le soutient).

| # | Affirmation R1 (fichier) | Statut R2 | Ce que les sondes montrent |
|---|---|---|---|
| 1 | « 22 web_search + 13 gh api = le scan » (JOURNAL) | **INVALIDÉ** | Un survol, pas un scan. R2 : 333 sondes, 315 curl + 13 fetch + 5 Rust. |
| 2 | « ~58 000 entrées brutes » (JOURNAL, PR #6) | **INVALIDÉ** (méthode non reproductible) | La méthode de calcul R1 n'est pas dans le journal. Constat R2 : sommer `total_count` par page gonfle le chiffre (1 918 241 pour 66 pages). Dédup réelle R2 : 4 883 dépôts uniques (`dedup_gh.json`). |
| 3 | « 32 retenues / 4 rumeurs » (JOURNAL) | **NON VÉRIFIÉ** | Méthode de sélection non reproductible depuis le journal R1. Remplacé par S1–S14 de `JOURNAL-R2.md`. |
| 4 | « 81 tâches / ~100 h d'agent » (TODO R1) | **INVALIDÉ** | Pas assez pour le périmètre ; PLAN/TODO v2 non encore rédigé (voir § « Non fait »). |
| 5 | Spikes R1 `free_provider_failover` : « 60/60, 0 fuite » (CARTE, 10-TROUVAILLES) | **CORRIGÉ** | Le spike appelait des **mocks locaux**. Résultat valable pour le routeur uniquement, pas pour les fournisseurs gratuits. Toute donnée de fournisseur reste NON VÉRIFIÉE. |
| 6 | « Fournisseurs gratuits accessibles » (CARTE, 61 API) | **NON VÉRIFIÉ** | La liste `awesome-free-llm-apis` est un README. Aucune des 61 entrées n'a été sondée. |
| 7 | AI Horde, freellmapi.co, aichat.fyi, Puter, Pinggy : « accessible » | **NON VÉRIFIÉ** | Aucune sonde datée. Pinggy et Puter exigent probablement un compte ; non prouvé. AI Horde lit les prompts → exclu des données sensibles. |
| 8 | `agent-audit-logger-mcp` « gratuit 1 000 entrées/j » (ARGENT, 10-TROUVAILLES) | **NON VÉRIFIÉ** | La fiche PyPI existe (sonde 200), mais le palier gratuit n'est pas lu. Le palier payant £199/mois est une source R1 non sondée. |
| 9 | « Windows 365 for Agents 0,40 $/h, 50 h gratuites » (ARGENT) | **MORT** | Abonnement tenant payant : exige CB/compte pro. Aucune sonde possible sans payer. |
| 10 | « Agent 365 $15/utilisateur/mois » (ARGENT) | **MORT** | Payant, compte entreprise. |
| 11 | Offres ARGENT.md : 29 €/poste/mois, 99 € mission, 490 €/1 490 €, 5 €/mois, 19 €/mois, 349 € | **MORT** | Encaisser ces paiements exige un compte bancaire/prestataire de paiement avec pièce d'identité et souvent 18+. Pour un mineur de 17 ans : impossible sans représentant légal (voir `ARGENT-ZERO.md`). |
| 12 | « Le round 1 propose une monétisation sans CB » | **INVALIDÉ** | Aucune des offres R1 ne passe le filtre 17 ans / 0 € / sans CB / sans ID. |
| 13 | « AI Act dès 2026-08-02 » (R1, avant correction) | **INVALIDÉ** (déjà corrigé R1) | Restait dans une source tierce. Non reproduit en R2. |
| 14 | « Règlement (UE) 2026/1744 → Annexe III 2027-12-02 » (10-TROUVAILLES) | **NON VÉRIFIÉ** | Source secondaire (astltd.net). Pas de lecture du JOUE dans cette session. |
| 15 | « Amende ≤ 15 M€ / 3 % du CA » (AI Act art. 99) | **NON VÉRIFIÉ** | Source secondaire (datapace.ai). Chiffre plausible, non lu à la source. |
| 16 | « sqlite-vec 50k×384 p50 47,44 ms / rappel 1,0 » (spike R1) | **CONFIRMÉ** (mesure locale R1) | Spike réel (pas un mock) ; **non re-exécuté en R2**. Source externe `nihardaily` (54,69 ms) non lue à la source. |
| 17 | « px1_attestation : 500 entrées Ed25519, 139,8 µs/vérif » (spike R1) | **CONFIRMÉ** (R1, cryptography réelle) | Non re-exécuté en R2. Lié à `clients/proxtrace_agent.py`, pas à une ressource externe. |
| 18 | « 403 GitHub = R1 » (user ID 113060593) | **CONFIRMÉ** | Documenté dans le journal R1. R2 n'a pas atteint de 403 (espacement des requêtes). |
| 19 | « Codeberg, SourceHut, GitLab accessibles » (R1 implicite) | **CORRIGÉ** | Codeberg : échec ×2. SourceHut : lecture OK. GitLab : OK via fetch_page (pas curl). |
| 20 | « Gist/ repos à étudier pour JARVIS » (CARTE) | **CONFIRMÉ** partiellement | 3 gists retenus sur 1 000 bruts ; gist wake-to-pull (2026-12-30) = proposition, pas code. |
| 21 | « Trouvailles obscures » = pages 1 de recherche (CARTE 10 trouvailles) | **INVALIDÉ** | Les 10 trouvailles R1 sont des évidences de page 1 ; R2 en trouve des peu étoilées (Cordon 2 pts, VellaVeto 2 pts, agentaudit 0 ★ GitLab). |
| 22 | « Rust : cargo/rustc absents » (R1) | **CORRIGÉ** (R2) | `rustc 1.99.0` installé via npm `@toolchain-bin/*` (keyless). Édition de liens : `cc` système (`ld` présent). |
| 23 | « npm `rustc` 1.74.0 » (R2 egress note) | **CORRIGÉ** | La version réelle installée est **1.99.0** (`rustc --version` OK). |
| 24 | « Les 5 spikes simulent » (auto-critique du user) | **CONFIRMÉ** | Les spikes R1 `skill_audit`, `provenance_firewall`, `free_provider_failover` utilisent des jeux de données construits ; à traiter comme des démonstrations, pas des preuves de marché. |

## Non fait dans ce round (à dire explicitement)

- **Surfaces** : 12 surfaces répondues, objectif 15 : **non atteint**.
- **Pagination** : pages 1–3 GitHub ; objectif 2–10 : **non atteint**.
- **CARTE v2, PLAN-72H v2, TODO v2 (300+ tâches)** : **non rédigés**.
- **Spikes** : 2 Rust compilées + exécutées ; 1 workflow CI écrit, **non exécuté sur GitHub** ; objectif ≥ 12 preuves exécutées : **non atteint** (voir `spikes/RESULTS.md`).
- **Description PR #6** : à réécrire (voir `/tmp/pr_body_r2.md` ou PR).
