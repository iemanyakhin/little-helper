#!/bin/bash
# Sign development builds with the local identity "Little Helper Dev" and a fixed identifier
# (dev.littlehelper.<binary name>), so their designated requirement stays the same across rebuilds
# and Keychain "Always Allow" approvals keep working (spec: dev-signing).
#
# Usage: scripts/dev-sign.sh [binary...]   (default: <target>/debug/lh and <target>/debug/lhd)
#
# Environment: LH_DEV_IDENTITY, LH_DEV_KEYCHAIN (see dev-cert.sh), CARGO_TARGET_DIR. codesign only
# finds identities in keychains on the user search list (the login keychain is), even with
# `--keychain`, so a test keychain must be added to the search list while signing.
set -euo pipefail

NAME="${LH_DEV_IDENTITY:-Little Helper Dev}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

if [ "$(uname -s)" != Darwin ]; then
  echo "dev-sign.sh: signing is only needed on macOS; nothing to do."
  exit 0
fi

keychain_args=()
if [ -n "${LH_DEV_KEYCHAIN:-}" ]; then
  keychain_args=("$LH_DEV_KEYCHAIN")
fi

# SHA-1 of the identity. Without `-v`: a self-signed certificate is not "valid" for the system
# trust policy, but codesign signs with it by hash and the designated requirement pins its hash.
HASH="$(security find-identity -p codesigning ${keychain_args[@]+"${keychain_args[@]}"} 2>/dev/null |
  awk -v name="\"$NAME\"" 'index($0, name) { print $2; exit }')"
if [ -z "$HASH" ]; then
  echo "dev-sign.sh: code-signing identity \"$NAME\" not found." >&2
  echo "Create it once with: scripts/dev-cert.sh" >&2
  exit 1
fi

if [ "$#" -eq 0 ]; then
  TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
  set -- "$TARGET/debug/lh" "$TARGET/debug/lhd"
fi

for bin in "$@"; do
  if [ ! -f "$bin" ]; then
    echo "dev-sign.sh: $bin not found; build first (scripts/build-dev.sh)" >&2
    exit 1
  fi
  id="dev.littlehelper.$(basename "$bin")"
  # Per-binary entitlements (lhd: calendar access under the hardened runtime). They do not change
  # the designated requirement, so Keychain approvals stay valid.
  ent=()
  if [ -f "$ROOT/scripts/entitlements/$(basename "$bin").plist" ]; then
    ent=(--entitlements "$ROOT/scripts/entitlements/$(basename "$bin").plist")
  fi
  codesign --force --sign "$HASH" --identifier "$id" --options runtime ${ent[@]+"${ent[@]}"} "$bin"
  echo "signed $bin as $id with \"$NAME\""
done
