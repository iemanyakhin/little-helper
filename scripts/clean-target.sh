#!/bin/sh
# Free disk taken by target/. Deleting individual build-hash dirs is NOT safe (cargo still
# considers them fresh and linking fails), so this only removes incremental caches (safe:
# cargo rebuilds them) and, with --all, the whole target dir.
set -eu
cd "$(dirname "$0")/.."
if [ "${1:-}" = "--all" ]; then
  rm -rf target
else
  rm -rf target/debug/incremental target/release/incremental
fi
du -sh target 2>/dev/null || true
