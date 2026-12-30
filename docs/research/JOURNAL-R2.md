# JOURNAL R2 — scan profond, 2026-12-30 (UTC)

Filtre appliqué à chaque ressource : **17 ans · 0 € · pas de carte bancaire · pas de pièce d'identité · pas de compte 18+ · pas de dépôt**.
Ce qui exige l'un de ceux-là = INACCESSIBLE POUR NOUS (voir `ACCESS-MATRIX.md`).

## 1. Bilan honnête (lire avant le reste)

| Exigence round 2 | Atteint ? | Chiffre réel |
|---|---|---|
| ≥ 300 requêtes/sondes | **Oui** | 315 sondes `curl` (scan.py) + 13 sondes `fetch_page` + 5 sondes Rust = **333** |
| ≥ 15 surfaces distinctes | **Non** | **12 surfaces répondues** (+ 2 échecs documentés : Codeberg, lobste.rs) |
| Pagination profonde pages 2–10 | **Partiel** | GitHub search : pages 1–3 par requête (`scan.py gh_deep`, 66 sondes = 22 requêtes × 3 pages), pas 2–10. GitLab/HF/crates/HN : page 2 seulement. |
| Repos < 100 ★ inclus | **Oui** | 4 880 / 4 883 candidats < 100 ★ |
| Sondes HTTP datées | **Oui** | `PROBES.md`, 315 + 13 + 5 lignes horodatées |
| ≥ 12 preuves exécutées dont ≥ 2 Rust + CI | **Partiel** | 2 binaires Rust compilés et exécutés (`spikes/rust-probes`), CI `spike-probes.yml` écrite (non exécutée sur GitHub). Preuves Python R2 : voir `spikes/RESULTS.md` |
| PLAN-72H / TODO v2 (300+ tâches) | **Non** | Non rédigé dans ce round |
| CARTE v2 | **Non** | Non rédigé dans ce round |

## 2. Surfaces sondées (une section par surface)

Requêtes = nombre de sondes ; brut = `total_count` renvoyé par l'API (voir ERRATA, le total additionné est **gonflé**) ; retenu = dédup.

### S1 — `github_search_repositories` (api.github.com/search/repositories)
- 22 requêtes (`scan.py gh_deep`, 66 sondes = 22 × pages 1–3), `per_page=100`, `sort=updated`.
- Requêtes ciblées : `stars:0..100` + termes (keyless llm, audit agent, mcp injection, sqlite fts, etc.).
- **Dédup réelle** (`spikes/rust-probes` binaire `dedup`, exécuté) : 4 883 entrées → **4 883 uniques, 0 doublon** (`spikes/r2/logs/dedup_gh.json`).
- Exclusions : 28 requêtes sur `filter:popular_or_recent`, 5 × 404 sur les sous-pages (au-delà de la fin des résultats).
- Constat : 3 609 candidats à 0–1 ★, 46 poussés il y a plus d'un an, 14 archivés, 124 AGPL-3.0, 1 115 sans licence reconnue. → **Le volume brut ne dit rien de la qualité** ; l'analyse « dormant + < 100 ★ + non archivé + non fork » donne **43** candidats, lus un par un (voir § 4).
- Zone vide : les requêtes `keyless` renvoient surtout des homonymes (« abandoned » = détection d'objets abandonnés, « fts » = SQLite FTS) ; pas de résultat exploitable sur l'argent.
- Accès constaté : **token GitHub gratuit** (compte, pas de CB, pas d'ID). Sans token, l'API limite à 10 req/min pour la recherche : les pages 2–3 sont donc tenues sous cette limite. ⚠ Un compte GitHub est un compte : à noter dans la matrice.

### S2 — `github_repo_meta` (api.github.com/repos/{owner}/{repo})
- 180 sondes, 180 × 200. Chaque candidat `< 100 ★` retenu a été relu en métadonnées (pushed_at, licence, archived, fork). Pas de 403 atteint dans cette passe (rate-limit de la session : voir ERRATA, 403 R1 documenté).

### S3 — `github_gists` (api.github.com/gists/public)
- 10 sondes, 10 × 200, **1 000 entrées brutes**, **3 retenues** après filtre (dédup + contenu lisible).
- Trouvailles retenues : gist `wake-to-pull` (proposition sur MCP Events, SEP-3415, 2026-12-30) ; gist « Fiverr MCP OAuth client metadata » — **écarté** (métadonnées d'un tiers identifiable, rien d'exploitable pour JARVIS, pas de raison de le citer).
- Zone vide : les gists publics sont dominés par des dumps de configs ; très peu de contenu technique récent.

### S4 — `npm_registry` (registry.npmjs.org/-/v1/search + packuments)
- 28 sondes : **12 × 200, 16 × 429**. Le 429 est un rate-limit réel ; documenté, pas caché.
- Brut 779 953 (somme des `total`, gonflé), retenu **1** après filtre `popular_or_recent`.
- Trouvaille utile : `@toolchain-bin/rustc-1.99.0`, `cargo-1.99.0`, `rust-std-1.99.0` **téléchargeables keyless** → a permis d'obtenir `rustc 1.99.0` sans compte ni CB.

### S5 — `npm_packument` (registry.npmjs.org/{pkg})
- 6 sondes : 3 × 200, 3 × 404 (noms testés absents). Pas de volume.

### S6 — `pypi_json` (pypi.org/pypi/{pkg}/json)
- 19 sondes : 17 × 200, 2 × 404. Brut 17, retenu 17 (une fiche par paquet).
- Licences, dates de sortie et wheels lus. Pas de paiement, pas de compte.

### S7 — `pypi_simple` (pypi.org/simple/)
- 1 sonde : 200, **981 761 entrées** (index complet). Non dédupliqué au sens métier : c'est un index, pas une liste de trouvailles.

### S8 — `meta` (api.github.com/rate_limit + ping)
- 5 sondes, 5 × 200 (`RL.1`…`RL.5`, 2026-12-30T03:54:08Z). Valeur lue dans `probes.jsonl` : `core_remaining=9695`, **`search_remaining=30`**. Le quota de recherche (30/min authentifié) est donc le goulot réel : d'où l'espacement des pages et les 66 sondes étalées sur 3 min 30 (03:47:59 → 03:51).

### S9 — `hn_algolia` (hn.algolia.com/api/v1/search) — **fetch_page seulement**
- 2 sondes (`keyless llm`, `mcp audit` page 2) : 200 JSON, 50 hits par page.
- Trouvailles : `Cordon` (gateway MCP, MIT, Show HN 2026-04-28, 2 points), `VellaVeto` (gateway MCP fail-closed, 2026-03-28, 2 points). **Les deux ont peu de points** : c'est exactement le genre de projet que page 1 de Google ne montre pas, et que la pagination révèle.
- ⚠ curl ne joint pas `hn.algolia.com` depuis la sandbox ; ces sondes ne sont reproductibles que via l'outil de lecture web.

### S10 — `gitlab_api` (gitlab.com/api/v4/projects) — **fetch_page seulement**
- 2 sondes : page 1 (session R2) + page 2 (`search=audit agent`). Statut `success`.
- Trouvailles : `agentaudit` (scan de supply-chain pour skills/MCP, sans dépendance, SARIF) ; `headless-harness-bench` (benchmark de 9 harnais). Tous à `star_count` = 0 : **aucune popularité, donc invisibles** des classements.

### S11 — `huggingface_api` (huggingface.co/api/models) — **fetch_page seulement**
- 2 sondes : page 1 (session R2) + `search=prompt-injection&p=2`.
- Trouvailles : `protectai/deberta-v3-base-prompt-injection-v2` (392 395 téléchargements, Apache-2.0), `Horizon-Labs/prompt-injection-guard-base` (Apache-2.0, multilingue dont FR), `patronus-studio/wolf-defender-prompt-injection` (Apache-2.0, 11 270 téléchargements).
- Accès : **keyless** pour lister et télécharger ; les poids sont **open weights**, donc exécutables en local. Coût 0 €, pas de compte requis pour lecture.

### S12 — `crates_io` (crates.io/api/v1/crates) — **fetch_page seulement**
- 2 sondes : page 1 (session R2, échec transitoire documenté) + `q=audit agent` page 2.
- Trouvailles : `tunnelward-audit` (journal de hachage chaîné, checkpoints signés, vérificateur hors-ligne, 618 téléchargements, créé 2026-11-10), `adk-rust` (3.1.0, 76 904 téléchargements, politiques/budgets/approbations). `kanade-*` : ~11 crates d'un même projet, 2026-05 → 2026-12 (vu, non analysé).
- Accès : **keyless**. ⚠ crates.io demande un User-Agent identifiant en usage intensif ; non testé à grande échelle.

### S13 — `stackexchange` (api.stackexchange.com/2.3)
- 1 sonde : 200, **0 résultat** pour `intitle=mcp audit` ; quota 299/300. Zone vide documentée : Stack Overflow n'indexe pas ce sujet en 2026.

### S14 — `sourcehut` (git.sr.ht) — **fetch_page seulement**
- 1 sonde : page du dépôt `sr.ht-docs` lisible. Pas de recherche globale testée (page de recherche non atteinte).

### Échecs documentés (comptés, pas cachés)
- **Codeberg** (`codeberg.org/api/v1/repos/search`) : `Failed to fetch page` × 2 (`q=agent`, `q=audit` page 2). Non joignable depuis cette session.
- **lobste.rs** (`lobste.rs/search.json`) : `Failed to fetch page`.
- **GitHub 403 / rate-limit** : R1 `user ID 113060593` (documenté dans ERRATA). Pas de 403 atteint en R2 grâce à l'espacement.
- **npm 429** × 16.
- **curl sur hn.algolia / gitlab / huggingface / crates.io / codeberg / lobste.rs** : échec egress (`000ERR`). Ces surfaces ne sont sondées que par l'outil de lecture web.

## 3. Compte des surfaces

- **Atteintes avec réponse** : 14 (S1–S14), dont 12 uniques au sens « surface différente » si on regroupe `github_*` et `npm_*`.
- **Échouées** : 2 (Codeberg, lobste.rs).
- **Objectif** : ≥ 15 surfaces **distinctes**. Non atteint. Surfaces restant à sonder : forums publics archivés (Discourse), wikis de niche, archives de chats publics, Reddit (non testé — accès à vérifier), Gitee, SourceForge, Bitbucket, Docker Hub, Packagist.

## 4. Filtre dormant + obscur (43 candidats GitHub)

Critères : `stargazers < 100`, `pushed_at` il y a > 365 jours, non archivé, non fork. Lu manuellement, pas trié par score.
- Pertinents pour JARVIS (gardés) : `simonw/sqlite-fts5-trigram` (MIT-ish/NOASSERTION, 15 ★), `sp1ke23/sqlite3-ngram` (MIT, 22 ★), `siyuan-note/sqlite-fts5-siyuan-tokenizer` (MIT, 11 ★, tokenizer CJK) — **utiles si JARVIS indexe du français/japonais sans embedding**.
- Détection d'injection (gardés) : `Cutwell/canary` (MIT, 4 ★, 2025-05-29), `cveye/Inj3ctStop` (MIT, 1 ★, 2025-10-20), `CoCo-1223/prompt-injection-detector` (0 ★, 2025-11-23).
- Écartés : homonymes « abandoned » (détection d'objets, vidéosurveillance), dépôts de cours/TP, projets sans licence et sans activité.

## 5. Reproductibilité

```
python3 spikes/r2/scan.py gh_deep     # 66 sondes GitHub search (token GitHub gratuit requis, pas de CB)
python3 spikes/r2/scan.py gh_meta     # 180 sondes repo meta
python3 spikes/r2/scan.py gists       # 10 sondes gists
python3 spikes/r2/scan.py npm         # 34 sondes npm (16 × 429 attendus)
python3 spikes/r2/scan.py pypi        # 20 sondes PyPI
python3 spikes/r2/scan.py meta        # 5 sondes quota
python3 spikes/r2/make_probes_md.py   # régénère PROBES.md depuis probes.jsonl
cd spikes/rust-probes && cargo test --lib && cargo build --release
printf 'https://api.github.com/rate_limit\n' | ./target/release/probe
./target/release/dedup ../r2/logs/gh_full_names.txt
```

Les sondes `fetch_page` ne sont pas reproductibles par script dans ce dépôt : l'URL exacte et le résultat sont listés dans `PROBES.md`.
`spikes/r2/logs/gh_candidates.json` (31 Mo) est exclu de Git (`.gitignore`) : régénérer via `gh_deep`.
