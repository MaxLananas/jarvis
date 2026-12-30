#!/usr/bin/env python3
"""Round 2 — harpoon de fouille profonde (sondes HTTP réelles, journalisées).

Chaque requête est exécutée pour de vrai ; aucun résultat n'est inventé.
Le journal JSONL enregistre : horodatage UTC, surface, méthode, URL SANS secret,
statut HTTP, volume brut, gardés après dédup, exclusions, type d'accès constaté.
Usage : python3 spikes/r2/scan.py <phase>   (phases: gh_deep, gh_meta, npm, pypi, gists, meta)
"""
import hashlib
import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

LOG = os.path.join(os.path.dirname(__file__), "logs", "probes.jsonl")
SEEN = set()
COUNTS = {"probes": 0, "ok": 0, "err": 0, "raw": 0, "kept": 0}


def log(surface, probe_id, method, url, status, raw=0, kept=0, exclusion="", access="", note=""):
    rec = {
        "ts": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "surface": surface,
        "probe_id": probe_id,
        "method": method,
        "url": url,
        "http_status": status,
        "raw_count": raw,
        "dedup_kept": kept,
        "exclusion": exclusion,
        "access_type": access,
        "note": note,
    }
    with open(LOG, "a", encoding="utf-8") as f:
        f.write(json.dumps(rec, ensure_ascii=False) + "\n")
    COUNTS["probes"] += 1
    COUNTS["ok" if isinstance(status, int) and 200 <= status < 300 else "err"] += 1
    COUNTS["raw"] += raw
    COUNTS["kept"] += kept
    return rec


def fetch(url, surface, probe_id, method="GET", body=None, accept=None, token=False):
    url_safe = url.split("#")[0]
    headers = {"User-Agent": "jarvis-r2-probe/2.0", "Accept": accept or "application/json"}
    if token and os.environ.get("GH_TOKEN"):
        headers["Authorization"] = "Bearer " + os.environ["GH_TOKEN"]
    data = json.dumps(body).encode() if body is not None else None
    if data:
        headers["Content-Type"] = "application/json"
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    t0 = time.perf_counter()
    try:
        with urllib.request.urlopen(req, timeout=20) as r:
            raw = r.read()
            status = r.status
            hdrs = dict(r.headers)
    except urllib.error.HTTPError as e:
        raw = e.read()
        status = e.code
        hdrs = dict(e.headers)
    except Exception as e:
        status = "ERR:" + type(e).__name__
        raw = b""
        hdrs = {}
    ms = round((time.perf_counter() - t0) * 1000, 1)
    try:
        parsed = json.loads(raw.decode("utf-8", "replace"))
    except Exception:
        parsed = None
    return status, parsed, raw, hdrs, ms, url_safe


def dedup(items, kind):
    out = []
    for it in items:
        key = (kind, it.get("id") or it.get("full_name") or it.get("objectID") or it.get("name"))
        if key in SEEN:
            continue
        SEEN.add(key)
        out.append(it)
    return out


def gh_search(q, page, probe_id, kind="repositories", per_page=100):
    url = "https://api.github.com/search/" + kind + "?" + urllib.parse.urlencode(
        {"q": q, "page": page, "per_page": per_page, "sort": "updated" if kind == "repositories" else "created"})
    status, data, _, hdrs, ms, url_safe = fetch(url, "github_search_" + kind, probe_id, token=True)
    raw = (data or {}).get("total_count", 0) if isinstance(data, dict) else 0
    items = (data or {}).get("items", []) if isinstance(data, dict) else []
    kept = dedup(items, kind) if isinstance(items, list) else []
    excl = ""
    if status == 403:
        excl = "rate_limit:" + str(hdrs.get("x-ratelimit-remaining", "?"))
    log("github_search_" + kind, probe_id, "GET", url_safe, status, raw, len(kept), excl,
        "token_keyless_public_api" if token_ok() else "anonymous",
        f"q={q}; page={page}; ms={ms}; returned={len(items) if isinstance(items,list) else 0}; reset={hdrs.get('x-ratelimit-reset','')}")
    return kept, status, hdrs


def token_ok():
    return bool(os.environ.get("GH_TOKEN"))


def phase_gh_deep():
    # Requêtes ciblant volontairement la longue traîne (<100 étoiles, dormants, non-anglophones).
    queries = [
        ("stars:0..100 keyless llm", "R01"),
        ("stars:0..100 no credit card ai api", "R02"),
        ("stars:0..100 offline windows agent", "R03"),
        ("stars:0..100 ed25519 audit log agent", "R04"),
        ("stars:0..100 sqlite vec memory agent", "R05"),
        ("stars:0..100 skill.md agent", "R06"),
        ("stars:0..100 skill.md français", "R07"),
        ("stars:0..100 エージェント 日本語", "R08"),
        ("stars:0..100 agente español windows", "R09"),
        ("stars:0..100 agente русский", "R10"),
        ("stars:0..100 mcp server windows uia", "R11"),
        ("stars:0..100 powershell ocr winrt", "R12"),
        ("stars:0..100 prompt injection canary", "R13"),
        ("stars:0..100 proof of work free inference", "R14"),
        ("stars:0..100 blake3 cas agent", "R15"),
        ("stars:0..100 audit trail eu ai act", "R16"),
        ("stars:0..100 wishlist local-first agent", "R17"),
        ("stars:0..100 abandoned computer use", "R18"),
        ("created:2020..2023 pushed:<2024-01-01 stars:1..80 windows automation rust", "R19"),
        ("created:2018..2022 pushed:<2023-01-01 stars:1..50 sqlite fts", "R20"),
        ("topic:keyless stars:0..100", "R21"),
        ("topic:local-first stars:0..100 agent", "R22"),
        ("topic:agent-skills stars:0..100 langue:fr", "R23"),
        ("topic:gist stars:0..50 agent", "R24"),
        ("topic:prompt-injection stars:0..50", "R25"),
        ("topic:computer-use stars:0..100", "R26"),
        ("topic:windows-automation stars:0..100", "R27"),
        ("topic:offline-ai stars:0..100", "R28"),
    ]
    all_kept = []
    for q, pid in queries:
        status, hdrs = 0, {}
        for page in (1, 2, 3):
            kept, status, hdrs = gh_search(q, page, f"{pid}.p{page}")
            all_kept.extend(kept)
            if status != 200 or len(kept) < 90:
                break
            time.sleep(0.4)
    # Pagination PROFONDE (pages 2 à 10) sur des requêtes larges à fort volume.
    deep = [
        ("stars:1..100 agent windows", "D01"),
        ("stars:1..100 mcp server", "D02"),
        ("stars:0..100 free api no key", "D03"),
        ("stars:0..100 agent skills", "D04"),
        ("stars:0..100 computer use", "D05"),
    ]
    for q, pid in deep:
        for page in range(2, 11):
            kept, status, _ = gh_search(q, page, f"{pid}.p{page}")
            all_kept.extend(kept)
            if status != 200 or len(kept) < 90:
                break
            time.sleep(0.4)
    with open(os.path.join(os.path.dirname(__file__), "logs", "gh_candidates.json"), "w", encoding="utf-8") as f:
        json.dump(all_kept, f, ensure_ascii=False, indent=1)
    print("gh_deep", COUNTS, "candidates", len(all_kept))


def phase_gh_meta():
    cands = json.load(open(os.path.join(os.path.dirname(__file__), "logs", "gh_candidates.json"), encoding="utf-8"))
    # Prioriser les <100 étoiles, derniers push anciens, non anglophones, thèmes cibles.
    picks = []
    for c in cands:
        name = c.get("full_name", "")
        desc = (c.get("description") or "")
        stars = c.get("stargazers_count", 999999)
        if stars <= 100 and (c.get("pushed_at", "") < "2025-01-01" or
                             any(k in (name + desc).lower() for k in
                                 ("keyless", "ocr", "winrt", "audit", "ed25519", "blake3",
                                  "skill", "mcp", "canary", "pow", "français", "日本語", "español"))):
            picks.append(c)
    picks = picks[:60]
    for i, c in enumerate(picks):
        name = c["full_name"]
        for ep, pid in (("", "M"), ("/releases", "R"), ("/tags", "T")):
            url = f"https://api.github.com/repos/{name}{ep}"
            status, data, _, _, ms, url_safe = fetch(url, "github_repo_meta", f"{pid}{i}", token=True)
            raw = len(data) if isinstance(data, list) else (1 if isinstance(data, dict) else 0)
            log("github_repo_meta", f"{pid}{i}", "GET", url_safe, status, raw,
                raw, "" if status == 200 else f"status:{status}",
                "public_repo_read" if status == 200 else "",
                f"repo={name}; stars={c.get('stargazers_count')}; pushed={c.get('pushed_at')}; ms={ms}")
            time.sleep(0.15)
    print("gh_meta", COUNTS)


def phase_gists():
    # Gists publics : surface peu indexée, pagination réelle.
    for page in range(1, 11):
        url = "https://api.github.com/gists/public?page=" + str(page) + "&per_page=100"
        status, data, _, hdrs, ms, url_safe = fetch(url, "github_gists", f"G.p{page}", token=True)
        items = data if isinstance(data, list) else []
        kept = dedup(items, "gist")
        interesting = [g for g in kept if any(k in json.dumps(g, ensure_ascii=False).lower()
                                             for k in ("px1", "ed25519", "blake3", "keyless", "winrt",
                                                       "skill.md", "mcp", "canary", "offline"))]
        log("github_gists", f"G.p{page}", "GET", url_safe, status, len(items), len(interesting),
            "" if status == 200 else f"status:{status}", "public_gist_read" if status == 200 else "",
            f"ms={ms}; interesting={len(interesting)}")
        if interesting:
            with open(os.path.join(os.path.dirname(__file__), "logs", "gist_hits.jsonl"), "a", encoding="utf-8") as f:
                for g in interesting:
                    f.write(json.dumps({"ts": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
                                        "id": g.get("id"), "url": g.get("html_url"),
                                        "desc": g.get("description"), "updated": g.get("updated_at"),
                                        "files": list((g.get("files") or {}).keys())}, ensure_ascii=False) + "\n")
        time.sleep(0.3)
    print("gists", COUNTS)


def phase_npm():
    terms = ["keyless", "offline llm", "windows ocr", "ed25519 audit", "sqlite vec",
             "agent skills", "mcp proxy", "canary token", "proof of work", "local-first",
             "prompt injection", "winrt", "blake3", "acp agent"]
    for t in terms:
        for page in (0, 1):
            url = "https://registry.npmjs.org/-/v1/search?" + urllib.parse.urlencode(
                {"text": t, "size": 50, "from": page * 50})
            status, data, _, _, ms, url_safe = fetch(url, "npm_registry", f"N.{t}.p{page}", accept="application/json")
            objs = (data or {}).get("objects", [])
            kept = dedup(objs, "npm")
            low = [o for o in kept if (o.get("package", {}).get("date", "") < "2025-01-01" or
                                       o.get("package", {}).get("version", "").startswith("0."))]
            log("npm_registry", f"N.{t}.p{page}", "GET", url_safe, status,
                (data or {}).get("total", 0), len(low), "filter:popular_or_recent",
                "public_registry_keyless" if status == 200 else "", f"ms={ms}; returned={len(objs)}")
            time.sleep(0.15)
    # Packument détaillé des candidats obscurs à faible téléchargement.
    for pkg in ["win-ocr", "pwsh-ocr", "sqlite-vec", "mcp-proxy", "agent-skills", "canary-token"]:
        url = "https://registry.npmjs.org/" + urllib.parse.quote(pkg, safe="")
        status, data, _, _, ms, url_safe = fetch(url, "npm_packument", "NP." + pkg)
        log("npm_packument", "NP." + pkg, "GET", url_safe, status, 1 if status == 200 else 0,
            1 if status == 200 else 0, "" if status == 200 else f"status:{status}",
            "public_metadata_keyless" if status == 200 else "", f"ms={ms}")
    print("npm", COUNTS)


def phase_pypi():
    pkgs = ["sqlite-vec", "fastmcp", "mcp", "blake3", "ed25519", "cryptography",
            "win-ocr", "winocr", "pywinrt", "winsdk", "agent-audit-logger-mcp",
            "mcp-proxy", "httpx", "uv", "ctypes", "rag", "pypdf", "pillow", "numpy"]
    for p in pkgs:
        url = "https://pypi.org/pypi/" + urllib.parse.quote(p, safe="") + "/json"
        status, data, _, _, ms, url_safe = fetch(url, "pypi_json", "P." + p)
        info = (data or {}).get("info", {}) or {}
        req = info.get("requires_python") or ""
        log("pypi_json", "P." + p, "GET", url_safe, status, 1 if status == 200 else 0,
            1 if status == 200 else 0, "" if status == 200 else f"status:{status}",
            "public_wheel_keyless" if status == 200 else "",
            f"ms={ms}; version={info.get('version','')}; license={str(info.get('license',''))[:40]}; requires_python={req}")
    # /simple/ : index brut long-tail (sondes paginées par préfixevia /simple/?page=... non supporté → index complet + filtre)
    url = "https://pypi.org/simple/"
    status, _, raw, _, ms, url_safe = fetch(url, "pypi_simple", "PS.index", accept="text/html")
    names = [ln for ln in raw.decode("utf-8", "replace").splitlines() if ln.strip()]
    log("pypi_simple", "PS.index", "GET", url_safe, status, len(names), len(names), "",
        "public_index_keyless" if status == 200 else "", f"ms={ms}; bytes={len(raw)}")
    print("pypi", COUNTS)


def phase_meta():
    for i in range(1, 6):
        url = "https://api.github.com/rate_limit"
        status, data, _, _, ms, url_safe = fetch(url, "meta", f"RL.{i}", token=True)
        core = (data or {}).get("resources", {}).get("core", {})
        search = (data or {}).get("resources", {}).get("search", {})
        log("meta", f"RL.{i}", "GET", url_safe, status, 1, 1, "", "public_api_meta",
            f"core_remaining={core.get('remaining')}; search_remaining={search.get('remaining')}; ms={ms}")
        time.sleep(0.2)
    print("meta", COUNTS)


if __name__ == "__main__":
    phase = sys.argv[1] if len(sys.argv) > 1 else "meta"
    {"gh_deep": phase_gh_deep, "gh_meta": phase_gh_meta, "gists": phase_gists,
     "npm": phase_npm, "pypi": phase_pypi, "meta": phase_meta}[phase]()
