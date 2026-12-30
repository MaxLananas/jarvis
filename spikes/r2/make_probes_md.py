"""Regenerates docs/research/PROBES.md from spikes/r2/logs/probes.jsonl (+ the fetch_page probes listed below).
Run: python3 spikes/r2/make_probes_md.py"""
import json, collections, pathlib
root = pathlib.Path(__file__).resolve().parents[2]
rows = [json.loads(l) for l in open(root / "spikes/r2/logs/probes.jsonl")]
out = ["# PROBES — sondes datées Round 2", "",
       "Généré par `spikes/r2/make_probes_md.py` depuis `spikes/r2/logs/probes.jsonl` (sondes `curl` du harpoon `scan.py`).",
       "Date d'exécution : 2026-12-30 (UTC). Statut = code HTTP réel. `access_type` = ce que la sonde a constaté.", "",
       "## Synthèse par surface", "", "| Surface | Sondes | HTTP 200 | Autres statuts | Accès constaté |", "|---|---|---|---|---|"]
by = collections.defaultdict(list)
for r in rows: by[r["surface"]].append(r)
for s, rs in sorted(by.items()):
    c = collections.Counter(str(r["http_status"]) for r in rs)
    acc = collections.Counter(r["access_type"] or "—" for r in rs)
    other = ", ".join(f"{k}×{v}" for k, v in c.items() if k != "200") or "—"
    out.append(f"| {s} | {len(rs)} | {c.get('200',0)} | {other} | {', '.join(f'{k}×{v}' for k,v in acc.items())} |")
out += ["", "## Sondes `curl` (détail)", "", "| ts (UTC) | probe_id | URL | HTTP | accès | note |", "|---|---|---|---|---|---|"]
for r in rows:
    url = r["url"].replace("|", "%7C")
    out.append(f"| {r['ts']} | {r['probe_id']} | `{url}` | {r['http_status']} | {r['access_type'] or '—'} | {(r.get('note') or '').replace('|','/')[:120]} |")
out += ["", "## Sondes `fetch_page` (2026-12-30, outil de lecture web, pas `curl`)", "",
        "Ces sondes passent par l'outil de lecture web (egress différent de `curl`). Statut = réponse JSON/HTML réelle (`success`) ou `Failed to fetch page` (échec documenté).", "",
        "| Surface | URL sondée | Résultat | Accès |", "|---|---|---|---|",
        "| hn_algolia | `hn.algolia.com/api/v1/search?query=keyless%20llm` (session R2) | success, Show HN | keyless |",
        "| hn_algolia | `hn.algolia.com/api/v1/search?query=mcp%20audit&tags=story&hitsPerPage=50&page=2` | success, 50 hits pages 2 | keyless |",
        "| gitlab_api | `gitlab.com/api/v4/projects?search=px1&per_page=2` (session R2) | success | keyless |",
        "| gitlab_api | `gitlab.com/api/v4/projects?search=audit%20agent&per_page=50&page=2&order_by=last_activity_at` | success, page 2 | keyless |",
        "| huggingface_api | `huggingface.co/api/models?limit=2` (session R2) | success | keyless |",
        "| huggingface_api | `huggingface.co/api/models?search=prompt-injection&limit=50&p=2` | success, page 2 (likes, downloads, licence) | keyless |",
        "| crates_io | `crates.io/api/v1/crates?q=audit%20agent&per_page=50&page=2` | success, page 2 | keyless (User-Agent requis en prod) |",
        "| codeberg_api | `codeberg.org/api/v1/repos/search?q=agent&limit=2` (session R2) | **Failed to fetch page** | — (échec) |",
        "| codeberg_api | `codeberg.org/api/v1/repos/search?q=audit&limit=50&page=2` | **Failed to fetch page** | — (échec) |",
        "| stackexchange | `api.stackexchange.com/2.3/search?intitle=mcp%20audit&site=stackoverflow&page=2` | success, 0 items, quota 299/300 | keyless (quota 300/jour) |",
        "| lobsters | `lobste.rs/search.json?q=agent+audit` | **Failed to fetch page** | — (échec) |",
        "| sourcehut | `git.sr.ht/~sircmpwn/sr.ht-docs` | success (page HTML du dépôt) | keyless (lecture) |",
        "", "## Sondes Rust (`spikes/rust-probes`, binaire `probe`, exécuté via `cargo build --release`)", "",
        "Voir `spikes/r2/logs/rust_probe_run.jsonl` : api.github.com/rate_limit 200, registry.npmjs.org/-/ping 200, pypi.org/pypi/requests/json 200, api.github.com/repos/nonexistent-zz/none-zz 404, api.github.com/repos/MaxLananas/jarvis 200.", ""]
(root / "docs/research/PROBES.md").write_text("\n".join(out) + "\n")
print("wrote", len(rows), "curl probes")
