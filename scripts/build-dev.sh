#!/bin/bash
# Development build of `lh` and `lhd`, signed on macOS with the local identity (spec: dev-signing).
# Arguments go to `cargo build` (e.g. scripts/build-dev.sh --locked).
# One-time setup on macOS: scripts/dev-cert.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
cargo build -p lh-cli -p lhd "$@"
"$ROOT/scripts/dev-sign.sh"
# The service runs a pinned copy of lhd (spec: service-autostart); builds never replace it.
# Switching it is deliberate: `lh service update` signs its own copy (a plain `cargo build` works
# too) and on macOS each new build then asks once for Keychain access.
echo "built. The service keeps its pinned lhd; to switch it to this build: target/debug/lh service update"
