#!/bin/bash
# Developer .dmg of Little Helper for macOS: release build of the desktop app (Tauri) with `lh` and
# `lhd` inside the bundle, signed with the local "Little Helper Dev" identity (scripts/dev-cert.sh)
# when it exists, ad-hoc otherwise. Not notarized: Gatekeeper asks on first launch (README,
# «Сборка .dmg для разработчиков»).
#
# Usage: scripts/build-dmg.sh            → dist/Little-Helper-<version>-dev.dmg
#
# Needs: rustup Rust, Node.js + npm (the UI is built by Tauri's beforeBuildCommand), and the Tauri
# CLI (`cargo install tauri-cli --version '^2' --locked`; falls back to `npx @tauri-apps/cli@2`).
# Environment: CARGO_TARGET_DIR, LH_DEV_IDENTITY (default "Little Helper Dev").
#
# The app looks for `lhd` next to its own executable (apps/desktop/src-tauri/src/core.rs,
# `lhd_candidates`), so both CLI binaries go to Contents/MacOS. Its «Установить службу» and
# `lh service install` copy that `lhd` to the pinned service location; on macOS they refuse an
# ad-hoc signed `lhd` (Keychain approvals would not survive rebuilds), so a dmg without the dev
# identity installs the app but not the service.
set -euo pipefail

if [ "$(uname -s)" != Darwin ]; then
  echo "build-dmg.sh: macOS only." >&2
  exit 1
fi

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
export CARGO_TARGET_DIR="$TARGET"
NAME="${LH_DEV_IDENTITY:-Little Helper Dev}"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
APP_NAME="Little Helper"
DMG="$ROOT/dist/Little-Helper-$VERSION-dev.dmg"

# 1. UI dependencies for Tauri's beforeBuildCommand (`npm --prefix ui run build`).
if [ ! -d apps/desktop/ui/node_modules ]; then
  npm --prefix apps/desktop/ui ci
fi

# 2. Release binaries: the CLI and the daemon, then the app bundle (.app only; the dmg is made
#    below with hdiutil, without Finder scripting).
cargo build --release --locked -p lh-cli -p lhd
if cargo tauri --version >/dev/null 2>&1; then
  TAURI=(cargo tauri)
else
  TAURI=(npx --yes @tauri-apps/cli@2)
fi
(cd apps/desktop/src-tauri && "${TAURI[@]}" build --bundles app --no-sign)

APP="$TARGET/release/bundle/macos/$APP_NAME.app"
if [ ! -d "$APP" ]; then
  echo "build-dmg.sh: $APP not found after the Tauri build" >&2
  exit 1
fi
cp "$TARGET/release/lh" "$TARGET/release/lhd" "$APP/Contents/MacOS/"

# 3. Signing: nested binaries first, then the bundle (no --deep). Fixed identifiers keep the
#    designated requirement stable across builds, as scripts/dev-sign.sh does for debug builds.
HASH="$(security find-identity -p codesigning 2>/dev/null |
  awk -v name="\"$NAME\"" 'index($0, name) { print $2; exit }')"
if [ -n "$HASH" ]; then
  SIGN="$HASH"
  echo "signing with \"$NAME\""
else
  SIGN="-"
  echo "build-dmg.sh: identity \"$NAME\" not found; signing ad-hoc (create it with scripts/dev-cert.sh)." >&2
  echo "  An ad-hoc lhd cannot be installed as the service on macOS." >&2
fi
for bin in lh lhd; do
  ent=()
  if [ -f "scripts/entitlements/$bin.plist" ]; then
    ent=(--entitlements "scripts/entitlements/$bin.plist")
  fi
  codesign --force --sign "$SIGN" --identifier "dev.littlehelper.$bin" --options runtime \
    ${ent[@]+"${ent[@]}"} "$APP/Contents/MacOS/$bin"
done
codesign --force --sign "$SIGN" --identifier dev.littlehelper.desktop --options runtime \
  --entitlements scripts/entitlements/lh-desktop.plist "$APP"
codesign --verify --strict --verbose=1 "$APP"

# 4. The disk image: the app and a link to /Applications.
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
mkdir -p "$ROOT/dist"
rm -f "$DMG"
hdiutil create -volname "$APP_NAME $VERSION" -srcfolder "$STAGE" -fs HFS+ -format UDZO -ov "$DMG" >/dev/null
if [ "$SIGN" != "-" ]; then
  codesign --force --sign "$SIGN" "$DMG"
fi

echo "built $DMG ($(du -h "$DMG" | cut -f1))"
echo "Install: open the dmg, drag «${APP_NAME}» to Applications; first launch: right-click → Open."
