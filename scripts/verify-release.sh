#!/usr/bin/env bash
set -euo pipefail
python3 scripts/scan-secrets.py
if [ -d desktop/dist ]; then
  (cd desktop/dist && find . -type f -print0 | sort -z | xargs -0 sha256sum > ../../SHA256SUMS)
  echo "SHA256SUMS generated ($(wc -l < SHA256SUMS) files)"
fi
