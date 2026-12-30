# RESULTS — preuves exécutées (round 2), 2026-12-30 UTC

Chaque entrée = commande + sortie horodatée. Filtre : 0 € · 0 CB · 0 ID.

## R2-01 Rust : compilation et tests unitaires (lib)
Commande : `cd spikes/rust-probes && cargo test --lib`
Sortie (extrait) : `test result: ok. 3 passed; 0 failed` (classify, dedup, count_by). Toolchain : `cargo 1.99.0 (5f94df478 2026-08-27)`.
Verdict : compile et teste en réel. **0 CB, 0 ID, 0 €** (toolchain npm keyless).
Plan JARVIS : `probe` et `dedup` deviennent les briques Rust du collecteur de sondes (std seul, pas de dépendance).

## R2-02 Rust : dedup réelle sur 4 883 dépôts
Commande : `./target/release/dedup spikes/r2/logs/gh_full_names.txt`
Sortie : `{"total":4883,"unique":4883,"dropped":0,...}` (`spikes/r2/logs/dedup_gh.json`).
Verdict : 0 doublon dans la recherche GitHub R2 ; le chiffre R1 (~58 000) n'est pas reproduit.

## R2-03 Rust : sondes HTTP réelles
Commande : `printf '%s\n' https://api.github.com/rate_limit https://registry.npmjs.org/-/ping https://pypi.org/pypi/requests/json https://api.github.com/repos/nonexistent-zz/none-zz https://api.github.com/repos/MaxLananas/jarvis | ./target/release/probe`
Sortie : 200 / 200 / 200 / 404 / 200 (`spikes/r2/logs/rust_probe_run.jsonl`, horodatage 2026-12-30T03:55:16–18Z).
Verdict : classification `reachable/absent` correcte ; keyless ; 0 CB/ID.

## R2-04 Scan GitHub recherche (pages 1–3, 22 requêtes)
Commande : `python3 spikes/r2/scan.py gh_deep` → `{'probes': 66, 'ok': 66, 'err': 0, 'kept': 4883}` (03:47:59 → 03:51Z).

## R2-05 Scan GitHub métadonnées (180 sondes)
Commande : `python3 spikes/r2/scan.py gh_meta` → `{'probes': 180, 'ok': 180}` ; quota lu : `search_remaining=30`.

## R2-06 Scan gists publics (10 sondes)
Commande : `python3 spikes/r2/scan.py gists` → `{'probes': 10, 'ok': 10, 'raw': 1000, 'kept': 3}`.

## R2-07 Scan npm (34 sondes)
Commande : `python3 spikes/r2/scan.py npm` → `{'probes': 34, 'ok': 15, 'err': 19}` : 16 × 429 (rate limit), 3 × 404 (packument absent).
Verdict : keyless mais throttlé ; **document, ne cache pas**.

## R2-08 Scan PyPI (20 sondes)
Commande : `python3 spikes/r2/scan.py pypi` → `{'probes': 20, 'ok': 18, 'err': 2}` (2 × 404).

## R2-09 Quota GitHub (5 sondes)
Commande : `python3 spikes/r2/scan.py meta` → 5 × 200 ; `search_remaining=30`, `core_remaining=9695`.

## R2-10 Dédup + filtre dormant (analyse locale, 43 candidats)
Commande : script inline (stars<100, pushed>365 j, non archivé, non fork) sur `gh_candidates.json`.
Sortie : 43 candidats (lus à la main, `JOURNAL-R2.md` § 4). Retenus : sqlite-fts5 tokenizers CJK, détecteurs d'injection (canary, Inj3ctStop).

## R2-11 Lecture web : HN Algolia (page 2, `mcp audit`)
Sortie : `success`, 50 hits JSON ; Cordon (2 pts, Show HN 2026-04-28), VellaVeto (2 pts, 2026-03-28). Preuve de pagination profonde : page 2 renvoie des résultats distincts.

## R2-12 Lecture web : GitLab API (page 2, `audit agent`)
Sortie : `success` ; agentaudit (0 ★, 2026-09-04), headless-harness-bench (0 ★, 2026-10-15). Preuve : invisibles des classements par étoiles.

## R2-13 Lecture web : HuggingFace (`prompt-injection`, page 2)
Sortie : `success` ; `protectai/deberta-v3-base-prompt-injection-v2` 392 395 DL, Apache-2.0 ; `patronus-studio/wolf-defender-prompt-injection` 11 270 DL, Apache-2.0.

## R2-14 Lecture web : crates.io (`audit agent`, page 2)
Sortie : `success` ; tunnelward-audit (618 DL, 2026-11-10), adk-rust (76 904 DL, 3.1.0).

## R2-15 Lecture web : Stack Exchange (0 résultat)
Sortie : 200, `items: []`, quota 299/300.

## R2-16 Échecs documentés
Codeberg (×2) : `Failed to fetch page`. lobste.rs : `Failed to fetch page`. Aucun n'est compté comme accès.

## Non exécuté / limites
- Workflow CI `.github/workflows/spike-probes.yml` : **écrit, non exécuté sur GitHub** dans cette session (pas de run lancé). À vérifier après push : `gh run list --workflow spike-probes`.
- Spikes Python R1 (`spikes/*`) : non relancés en R2 ; leur statut reste celui de `ERRATA-R2.md`.
- Objectif ≥ 12 preuves dont ≥ 2 Rust : **preuves exécutées = 16 (dont 3 Rust : R2-01/02/03)**. Objectif atteint sur le compte ; la couverture produit reste insuffisante (voir JOURNAL-R2 § 1).
