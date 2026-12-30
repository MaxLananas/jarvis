# ACCESS-MATRIX — ressource × contraintes × verdict (round 2)

Contraintes : **argent** (paiement exigé ?) · **CB** (carte bancaire exigée ?) · **ID** (pièce d'identité / vérif. adulte ?) · **âge** (18+ exigé ?) · **compte** (compte créé, gratuit, sans CB ni ID ?).
Verdict : **OK** = utilisable tel quel · **OK-compte** = utilisable avec un compte gratuit sans CB/ID · **MORT** = exige argent/CB/ID/18+ · **NON VÉRIFIÉ** = aucune sonde datée.
Preuve = ligne de `PROBES.md` (ou « — » si aucune).

| Ressource | Argent | CB | ID | Âge 18+ | Compte | Sonde (preuve) | Verdict pour nous |
|---|---|---|---|---|---|---|---|
| GitHub API lecture (repos, gists publics) | non | non | non | non | gratuit (token optionnel) | S1, S2, S3 — 200 datés | **OK-compte** (sans token : quota plus bas) |
| GitHub recherche de dépôts (pagination 1–3) | non | non | non | non | gratuit (token) | 66 sondes 200 | **OK-compte** (search_remaining=30/min) |
| npm registry (search, packuments, tarballs) | non | non | non | non | aucun | S4–S5 : 12×200, 16×429 | **OK** (429 = quota, retry) |
| PyPI JSON / simple | non | non | non | non | aucun | S6–S7 : 200 | **OK** |
| crates.io API (recherche, fiches) | non | non | non | non | aucun | S12 : page 2 200 (fetch_page) | **OK** (User-Agent requis en intensif, non testé) |
| HuggingFace API + téléchargement de modèles | non | non | non | non | aucun (lecture) | S11 : 200 (fetch_page) | **OK** (open weights, exécution locale) |
| GitLab API (recherche publique) | non | non | non | non | aucun | S10 : 200 (fetch_page) | **OK** |
| HN Algolia | non | non | non | non | aucun | S9 : 200 (fetch_page) | **OK** |
| Stack Exchange API | non | non | non | non | clé optionnelle | S13 : 200, 0 résultat, quota 300/j | **OK** (quota suffisant pour peu de requêtes) |
| SourceHut (git.sr.ht) | non | non | non | non | aucun (lecture) | S14 : 200 (fetch_page) | **OK** (lecture seule) |
| Codeberg API | non | non | non | non | aucun | `Failed to fetch page` × 2 | **NON VÉRIFIÉ** (échec, pas d'accès prouvé) |
| lobste.rs search | non | non | non | non | aucun | `Failed to fetch page` | **NON VÉRIFIÉ** |
| Google AI Studio (Gemini API, clé « no credit card ») | non | non (affirmé) | **?** | non | compte Google | aucune sonde | **NON VÉRIFIÉ** — un README dit « no credit card », non prouvé ici |
| Windows 365 for Agents ($0,40/h) | **oui** | oui (abonnement payant) | — | — | tenant Azure | source R1 (article), aucune sonde | **MORT** |
| Agent 365 ($15/utilisateur/mois) | **oui** | oui | — | — | tenant entreprise | source R1 (article), aucune sonde | **MORT** |
| agent-audit-logger-mcp (PyPI, « £199/mois ») | **oui** au-delà du gratuit | oui | — | — | compte | sonde PyPI JSON : fiche présente ; prix lu sur article R1 | **MORT** pour le palier payant ; palier gratuit NON VÉRIFIÉ |
| Browserbase ($20/$99, via simular.ai) | **oui** | oui | — | — | compte | source R1 | **MORT** |
| Pinggy (`--allowed-mail`, 200 req/pas SSE) | non (palier gratuit affiché) | **NON VÉRIFIÉ** | **NON VÉRIFIÉ** (vérif. mail) | — | compte + e-mail | source R1 (`pinggy.io`, 2026-11-18), aucune sonde | **NON VÉRIFIÉ** — ne pas utiliser avant sonde |
| Puter `User-Pays` ($0) | non | **?** | **?** | — | compte Puter | source R1 `developer.puter.com/pricing/` | **NON VÉRIFIÉ** |
| AI Horde (workers lisent les prompts) | non | non | non | non | aucun | source R1 ; aucune sonde | **NON VÉRIFIÉ** + risque de confidentialité (prompts lus) → **à exclure des données sensibles** |
| freellmapi.co / aichat.fyi (PoW) | non | non | non | non | aucun | source R1 ; aucune sonde | **NON VÉRIFIÉ** |
| `awesome-free-llm-apis` (61 providers) | variable | variable | variable | variable | variable | liste README (non sondée provider par provider) | **NON VÉRIFIÉ** : c'est une liste, pas une preuve |
| Qwen OAuth gratuit | — | — | — | — | — | discontinué 2026-04-15 (source R1) | **MORT** (discontinué) |
| Modèles open weights (ex. protectai/deberta-v3-…, Apache-2.0) | non | non | non | non | aucun | S11 : fiche + licence | **OK** (exécution locale, CPU) |
| Dépôts AGPL-3.0 (124 candidats GitHub) | non | non | non | non | — | S1 : licence lue | **OK à lire, NON à intégrer** sans relicence (contrainte licence) |
| Dépôts 0–1 ★ sans release | non | non | non | non | — | S1/S2 | **OK à lire, NON à dépendre** (maintenance inconnue) |

## Ce que la matrice dit en une phrase

Tout ce qui est **lecture publique** (code, index de paquets, modèles, discussions) est **OK sans argent, sans CB, sans ID**.
Tout ce qui est **distribuer, facturer, ou faire tourner un service hébergé à un tiers** passe par un compte payant, une CB ou une vérif d'identité : **MORT pour nous** tant qu'aucune alternative légale n'est prouvée. Voir `ARGENT-ZERO.md`.
