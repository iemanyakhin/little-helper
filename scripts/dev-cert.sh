#!/bin/bash
# One-time: create the local code-signing identity "Little Helper Dev" (self-signed certificate +
# private key, valid 10 years) in your login keychain, so that `scripts/dev-sign.sh` can give every
# development build of `lh` and `lhd` the same signature and Keychain "Always Allow" approvals
# survive rebuilds (spec: dev-signing).
#
# Idempotent: when the identity already exists the script says so and changes nothing.
#
# Environment (defaults in brackets; the overrides exist for tests):
#   LH_DEV_IDENTITY           certificate name ["Little Helper Dev"]
#   LH_DEV_KEYCHAIN           keychain file [login keychain]
#   LH_DEV_KEYCHAIN_PASSWORD  keychain password for the key partition list; when unset, `security`
#                             asks for it in the terminal (your login password)
#   OPENSSL                   openssl binary [/usr/bin/openssl (LibreSSL), else openssl on PATH]
set -euo pipefail

NAME="${LH_DEV_IDENTITY:-Little Helper Dev}"
KEYCHAIN="${LH_DEV_KEYCHAIN:-$HOME/Library/Keychains/login.keychain-db}"

if [ "$(uname -s)" != Darwin ]; then
  echo "dev-cert.sh: only needed on macOS (the Linux Secret Service does not bind access to binaries); nothing to do."
  exit 0
fi

has_identity() {
  security find-identity -p codesigning "$KEYCHAIN" 2>/dev/null | grep -qF "\"$NAME\""
}
has_certificate() {
  security find-certificate -c "$NAME" "$KEYCHAIN" >/dev/null 2>&1
}

if has_identity; then
  echo "Code-signing identity \"$NAME\" already exists in $KEYCHAIN; nothing to do."
  exit 0
fi
if has_certificate; then
  echo "dev-cert.sh: a certificate \"$NAME\" exists in $KEYCHAIN but without its private key." >&2
  echo "Delete it in Keychain Access (login > My Certificates / Certificates) and run this script again." >&2
  exit 1
fi

if [ -z "${OPENSSL:-}" ]; then
  if [ -x /usr/bin/openssl ]; then OPENSSL=/usr/bin/openssl; else OPENSSL="$(command -v openssl || true)"; fi
fi
if [ -z "$OPENSSL" ] || ! "$OPENSSL" version >/dev/null 2>&1; then
  echo "dev-cert.sh: openssl not found (set OPENSSL=/path/to/openssl)" >&2
  exit 1
fi

umask 077
WORK="$(mktemp -d "${TMPDIR:-/tmp}/lh-dev-cert.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

cat >"$WORK/openssl.cnf" <<CNF
[req]
distinguished_name = dn
prompt = no
[dn]
CN = $NAME
[codesign]
basicConstraints = critical,CA:false
keyUsage = critical,digitalSignature
extendedKeyUsage = critical,codeSigning
subjectKeyIdentifier = hash
CNF

echo "Creating a self-signed code-signing certificate \"$NAME\" (10 years) with $("$OPENSSL" version)..."
"$OPENSSL" req -x509 -newkey rsa:2048 -nodes -sha256 -days 3650 \
  -config "$WORK/openssl.cnf" -extensions codesign \
  -keyout "$WORK/key.pem" -out "$WORK/cert.pem" 2>/dev/null

# PKCS#12 with SHA1/3DES: the format `security import` reads, and supported by LibreSSL and
# OpenSSL 3 alike (OpenSSL 3's default AES/PBKDF2 container fails to import on macOS).
LH_P12_PASS="$("$OPENSSL" rand -hex 16)"
export LH_P12_PASS
"$OPENSSL" pkcs12 -export -name "$NAME" -inkey "$WORK/key.pem" -in "$WORK/cert.pem" \
  -keypbe PBE-SHA1-3DES -certpbe PBE-SHA1-3DES -macalg sha1 \
  -passout env:LH_P12_PASS -out "$WORK/identity.p12"

echo "Importing it into $KEYCHAIN; only /usr/bin/codesign may use the private key."
echo "(If the keychain is locked, macOS asks for its password.)"
security import "$WORK/identity.p12" -k "$KEYCHAIN" -f pkcs12 -P "$LH_P12_PASS" -T /usr/bin/codesign >/dev/null

# Let codesign use the key without a dialog on every signing (key partition list). `security import`
# names every key "Imported Private Key", so only do it when ours is the only key with that name.
KEY_LABEL="Imported Private Key"
same_label="$(security dump-keychain "$KEYCHAIN" 2>/dev/null | grep -cF "<blob>=\"$KEY_LABEL\"" || true)"
if [ "$same_label" = 1 ]; then
  echo "Allowing codesign to use the key without a dialog on every signing:"
  echo "  macOS asks for your keychain password (normally your login password) in this terminal."
  partition_args=(set-key-partition-list -S apple-tool:,apple: -s -l "$KEY_LABEL")
  if [ -n "${LH_DEV_KEYCHAIN_PASSWORD:-}" ]; then
    partition_args+=(-k "$LH_DEV_KEYCHAIN_PASSWORD")
  fi
  security "${partition_args[@]}" "$KEYCHAIN" >/dev/null || same_label=failed
fi
if [ "$same_label" != 1 ]; then
  echo "Note: the first signing shows a dialog \"codesign wants to sign using key\"; enter your login password and answer \"Always Allow\"."
fi

if has_identity; then
  echo "Done: code-signing identity \"$NAME\" is ready. Next: scripts/build-dev.sh"
else
  echo "dev-cert.sh: import finished but no code-signing identity \"$NAME\" was found in $KEYCHAIN" >&2
  exit 1
fi
