#!/bin/sh
# Remove build artifacts not touched for N minutes (default 120) from target/debug.
# Parallel builds leave one copy of every test binary per build hash (~200 MB each).
set -eu
cd "$(dirname "$0")/.."
age="${1:-120}"
for dir in target/debug/build target/debug/incremental target/debug/deps; do
  [ -d "$dir" ] || continue
  find "$dir" -mindepth 1 -maxdepth 2 -mmin +"$age" -exec rm -rf {} + 2>/dev/null || true
done
du -sh target 2>/dev/null || true
