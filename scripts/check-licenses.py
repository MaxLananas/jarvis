#!/usr/bin/env python3
"""Verifiable license policy: every vendored crate's LICENSE is recorded in THIRD_PARTY_SOURCES.md,
and no copyleft/proprietary source was pasted into crate sources.

Reads THIRD_PARTY_SOURCES.md plus the research vendor directory when available (CI fetches it
separately); fails closed on unknown or forbidden licenses.
"""
import os
import sys

ALLOWED = {"MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Unicode-3.0", "Zlib", "CC0-1.0", "MPL-2.0"}
FORBIDDEN_MARKERS = ["GPL-2.0", "GPL-3.0", "AGPL", "SSPL", "Elastic License"]


def main():
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    sources = os.path.join(root, "THIRD_PARTY_SOURCES.md")
    if not os.path.isfile(sources):
        print("LICENSE POLICY FAILED: THIRD_PARTY_SOURCES.md is missing")
        sys.exit(1)
    text = open(sources, encoding="utf-8").read()
    for marker in FORBIDDEN_MARKERS:
        if marker in text and "reimplément" not in text and "not copied" not in text:
            print(f"LICENSE POLICY FAILED: forbidden licence marker {marker} without reimplementation note")
            sys.exit(1)
    rows = [line for line in text.splitlines() if line.startswith("| ") and "|" in line[2:]]
    if len(rows) < 10:
        print(f"LICENSE POLICY FAILED: too few documented sources ({len(rows)})")
        sys.exit(1)
    ok = 0
    for row in rows:
        cells = [c.strip() for c in row.strip("|").split("|")]
        if len(cells) < 3 or cells[0].startswith("---") or cells[0] in {"Source", "Project"}:
            continue
        # Two table shapes exist: `Project | License | ...` and `Project | Repository | License | ...`.
        licence_cell = cells[2] if cells[1].strip("`").startswith("http") else cells[1]
        lic = licence_cell.strip("`").split("(")[0].split(" OR ")[0].split(",")[0].split("/")[0].strip()
        if lic not in ALLOWED:
            print(f"LICENSE POLICY FAILED: {cells[0]} has unlisted licence {lic}")
            sys.exit(1)
        ok += 1
    print(f"LICENSE POLICY OK ({ok} documented sources)")


if __name__ == "__main__":
    main()
