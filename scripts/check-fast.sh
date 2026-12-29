#!/usr/bin/env bash
# Time `cargo check` over the whole workspace.
# A cold first run can take minutes (downloads + full compile); warm runs, with a hot target dir,
# should hold under 10 seconds on a 16 GB machine. cargo check links nothing: this is the fast
# inner verification loop while developing. Binaries come from `cargo build --release`.
set -e
start=$(date +%s)
# -j 4 bounds parallelism: a cold build with dozens of rustc processes mmap'ing libcore exhausted
# the paging file on the project machine (error 1455). Warm checks only rebuild a few crates.
cargo check --workspace -j 4
elapsed=$(( $(date +%s) - start ))
echo "cargo check: ${elapsed}s"
if [ "$elapsed" -lt 10 ]; then echo "Goal <10s: met (warm target)."; fi
