#!/usr/bin/env python3
"""CI secret scan: refuse keys, tokens and authority seeds in tracked sources.

ponytail: pattern-based and deliberate; lift only when a dedicated scanner with pinned rules is wired in CI.
"""
import re
import subprocess
import sys

PATTERNS = [
    ("private key block", re.compile(r"-----BEGIN (?:RSA |EC |OPENSSH |PGP )?PRIVATE KEY-----")),
    ("ghp/gho token", re.compile(r"\bgh[pousr]_[A-Za-z0-9]{20,}\b")),
    ("aws key", re.compile(r"\bAKIA[0-9A-Z]{16}\b")),
    ("authority seed env assignment", re.compile(r"PX1_AUTHORITY_SEED\s*=\s*['\"]?[0-9a-fA-F]{64}")),
    ("password assignment", re.compile(r"(?i)(?:password|passwd|secret_key)\s*=\s*[\"'][^\"']{12,}[\"']")),
]

# Test fixtures intentionally contain example markers; everything else is scanned.
# Detector definitions and negative test fixtures deliberately contain example markers.
EXEMPT = ("tests/", "fuzz/", "docs/THREAT-MODEL.md", "THIRD_PARTY_SOURCES.md",
          "scripts/scan-secrets.py", "crates/jarvis/src/security.rs", "crates/fleet/src/queue.rs",
          "crates/fleet/src/sync.rs", "crates/fleet/tests/hardening.rs")


def tracked_files():
    out = subprocess.check_output(["git", "ls-files"], text=True)
    return [line for line in out.splitlines() if not line.startswith("vendor/")]


def main():
    findings = []
    for path in tracked_files():
        if path.endswith((".png", ".jpg", ".ico", ".pdf", ".bin", ".lock")) or any(path.startswith(e) for e in EXEMPT):
            continue
        try:
            text = open(path, encoding="utf-8").read()
        except (UnicodeDecodeError, OSError):
            continue
        for lineno, line in enumerate(text.splitlines(), 1):
            for label, pattern in PATTERNS:
                if pattern.search(line):
                    findings.append(f"{path}:{lineno}: {label}")
    if findings:
        print("SECRET SCAN FAILED:")
        for f in findings:
            print(" ", f)
        sys.exit(1)
    print(f"SECRET SCAN OK ({len(tracked_files())} tracked files)")


if __name__ == "__main__":
    main()
