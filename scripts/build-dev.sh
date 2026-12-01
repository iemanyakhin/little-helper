#!/bin/bash
# Development build of `lh` and `lhd`, signed on macOS with the local identity (spec: dev-signing).
# Arguments go to `cargo build` (e.g. scripts/build-dev.sh --locked).
# One-time setup on macOS: scripts/dev-cert.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
cargo build -p lh-cli -p lhd "$@"
"$ROOT/scripts/dev-sign.sh"
