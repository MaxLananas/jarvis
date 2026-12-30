#!/usr/bin/env python3
"""Spike 5 — jauge déterministe de qualité d'un SKILL.md (outil de fouille/adoption).

Détournement testé : les registres publics (skills.sh, agentskill.sh,
markdownregistry) indexent >40 000 SKILL.md sans garantie de qualité ; les
travaux récents (TheGoat395/Agent-Skills, SkillLearnBench, arXiv:2606.17819)
montrent que seuls les skills à déclencheur étroit + limites explicites + vérification
changent réellement le comportement. Ce spike fournit une porte de tri en 6 critères
pour décider quoi adopter dans `skills/<nom>/SKILL.md` de JARVIS.

Usage : .cache/venv/bin/python spikes/skill_audit/spike.py [chemin/SKILL.md ...]
Par défaut : évalue les deux fixtures (ponytail réel + skill synthétique vague).
"""
import json
import os
import re
import sys
import time

RULES = [
    ("frontmatter_nom_desc", 15, lambda t: bool(re.search(r"^---\n.*^name:.*^description:", t, re.S | re.M))),
    ("trigger_etroit", 15, lambda t: bool(re.search(r"(use when|when the user says|déclenche|quand|use on)", t, re.I))),
    ("etapes_concretes", 20, lambda t: len(re.findall(r"^\s*(?:\d+\.|[-*])\s+", t, re.M)) >= 5),
    ("limites_explicites", 15, lambda t: bool(re.search(r"(never cut|do not|n'importe|ne jamais|explicit limits|shortcut:|when to upgrade|skip)", t, re.I))),
    ("verification", 20, lambda t: bool(re.search(r"(\b(?:tests?|assert|self-check|verify|benchmark)\b|vérifi|preuve)", t, re.I))),
    ("budget_tokens", 15, lambda t: len(t.split()) * 1.33 < 5000),
]


def score(path: str) -> dict:
    with open(path, encoding="utf-8") as f:
        text = f.read()
    checks = {name: int(fn(text)) * weight for name, weight, fn in RULES}
    return {
        "file": os.path.basename(path),
        "score": sum(checks.values()),
        "checks": checks,
        "words": len(text.split()),
        "est_tokens": round(len(text.split()) * 1.33),
    }


def main() -> None:
    here = os.path.dirname(__file__)
    paths = sys.argv[1:] or [os.path.join(here, "fixtures", n) for n in ("ponytail.SKILL.md", "vague.SKILL.md")]
    t0 = time.perf_counter()
    results = [score(p) for p in paths]
    elapsed_ms = (time.perf_counter() - t0) * 1000
    assert len(results) >= 2
    assert results[0]["score"] - results[1]["score"] >= 40, "la jauge ne discrimine pas"
    out = {
        "spike": "skill_audit",
        "date_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "max_score": sum(w for _, w, _ in RULES),
        "elapsed_ms": round(elapsed_ms, 3),
        "results": results,
        "verdict": "ADOPTER (porte de tri pour skills/<nom>/SKILL.md)",
    }
    with open(os.path.join(here, "RESULTS.json"), "w", encoding="utf-8") as f:
        json.dump(out, f, indent=2)
    print(json.dumps(out, indent=2))


if __name__ == "__main__":
    main()
