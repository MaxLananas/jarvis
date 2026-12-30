#!/usr/bin/env bash
# Sign release artifacts with minisign (libre, Ed25519). Requires MINISIGN_SECRET_KEY in the
# environment (path to the secret key file, never committed) and minisign on PATH.
set -euo pipefail
: "${MINISIGN_SECRET_KEY:?MINISIGN_SECRET_KEY must point to a local secret key file}"
[ -f "$MINISIGN_SECRET_KEY" ] || { echo "secret key file not found" >&2; exit 1; }
for artifact in "$@"; do
  [ -f "$artifact" ] || { echo "missing artifact: $artifact" >&2; exit 1; }
  minisign -Sm "$artifact" -s "$MINISIGN_SECRET_KEY"
  minisign -Vm "$artifact" -p "${MINISIGN_PUBLIC_KEY:-${MINISIGN_SECRET_KEY%.secret}.pub}"
done
