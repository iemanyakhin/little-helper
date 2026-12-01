## Context

macOS Keychain ACLs for items created by `keyring` trust the creating program by its designated requirement (DR). Ad-hoc signatures (what `cargo build` produces on Apple Silicon) have a DR bound to the binary's hash, so every rebuild is a new app. A certificate-based DR (`identifier "dev.littlehelper.lhd" and certificate leaf = H"…"`) stays stable across rebuilds. Release builds will use Developer ID (later change).

## Decisions

1. **Creating the identity:** `openssl` generates a key + self-signed cert with `extendedKeyUsage=codeSigning`; packaged as PKCS#12 and imported into the login keychain with `security import … -T /usr/bin/codesign`. Trusting it for code signing (`security add-trusted-cert -p codeSign`) asks for the user's password — the script explains this. If `codesign` accepts the identity by its SHA-1 without trust settings, skip the trust step (verify on the dev Mac and record which path works).
2. **Signing:** `codesign --force --sign "Little Helper Dev" --identifier dev.littlehelper.<bin> --options runtime <bin>`; `--options runtime` is harmless for dev and matches release later.
3. **Timeout:** `secrets::with_timeout(op)` runs the blocking `keyring` call on a dedicated thread and waits on a channel with a deadline; on timeout the thread is detached (the OS call may finish later; its result is dropped). A process-wide semaphore of 1 avoids piling up blocked threads.
4. **Existing Keychain items** created by earlier ad-hoc builds keep their old ACL; after switching to the signed build the user approves once with "Always Allow" (documented), or re-saves keys with `lh secret set`.

## Risks / Trade-offs

- [macOS may still prompt once per item after the switch] → documented one-time step.
- [Detached blocked threads] → bounded by the semaphore; at most one stuck thread.

## Deviations and findings (implementation, 2026-12-01)

Verified on the dev Mac (macOS 15.5, arm64) in a throwaway keychain with a known password, never in the login keychain:

- **No trust step.** `codesign --sign <SHA-1>` accepts the self-signed, untrusted identity (`CSSMERR_TP_NOT_TRUSTED` in `security find-identity`); the result verifies (`codesign --verify --strict`), runs, and has the designated requirement `identifier "dev.littlehelper.lhd" and certificate leaf = H"…"`, identical for two different binaries. So `dev-cert.sh` does not call `security add-trusted-cert` (no admin/trust password prompt), and `dev-sign.sh` signs by SHA-1, found with `find-identity` without `-v`. Still unverified until task 3.3: that Keychain item ACLs honour this requirement for "Always Allow" (expected: the requirement compares hashes only, no trust evaluation).
- **Key partition list (added).** Without it, codesign's first use of the imported key shows a "codesign wants to sign using key" dialog. `dev-cert.sh` runs `security set-key-partition-list -S apple-tool:,apple: -s -l "Imported Private Key"` (password asked in the terminal; `LH_DEV_KEYCHAIN_PASSWORD` for tests). `security import` names every key "Imported Private Key" (the PKCS#12 friendly name is not used), and the label is the only usable filter, so the step runs only when exactly one key with that name exists in the keychain; otherwise the script tells the user to answer the dialog with "Always Allow".
- **PKCS#12 format.** Created with explicit `-keypbe PBE-SHA1-3DES -certpbe PBE-SHA1-3DES -macalg sha1`, which `security import` reads and which works with macOS LibreSSL 3.3 (`/usr/bin/openssl`, the default) and Homebrew OpenSSL 3.6 and 4.1 (`OPENSSL=` override); OpenSSL 3's default AES/PBKDF2 container does not import. All three were run through the script tests.
- **Search list.** codesign finds identities only in keychains on the user search list, even with `--keychain`; the login keychain is on it. Test overrides `LH_DEV_IDENTITY`/`LH_DEV_KEYCHAIN` exist; the opt-in temp-keychain tests (`LH_TEST_TEMP_KEYCHAIN=1`) add their keychain to the search list only while signing and restore the previous list.
- **Script tests** run against the real "Little Helper Dev" identity when it exists and are skipped otherwise (CI, Linux); "Identity missing" only reads the keychain. "Same designated requirement after rebuild" signs two different binaries both named `lhd` (the cargo-built `lh` and the test binary) instead of rebuilding `lhd` inside a test (time and memory on the 8 GB Mac).
- **Timeout wrapper.** `secrets::TimeoutStore` wraps only the OS store (`select`/`default_store`; the memory store used by tests is unaffected), so every OS call in `lh` and `lhd` goes through `with_timeout`. The semaphore is a process-wide permit (`Mutex<bool>` + `Condvar`) held by the helper thread until the OS call returns; waiting for a permit that a hung call still holds counts against the same deadline, so at most one thread is ever stuck. `LH_SECRET_TIMEOUT_S` takes whole seconds; invalid or `0` means the default. The message names the program (`current_exe` file name) and on macOS the Keychain approval and `scripts/dev-sign.sh`.
- **Task 1.2** needed no code change: key resolution and ChatGPT token loading already turn any secret-store error into class `auth`, and `auth` is not retried. Scenario tests cover both paths.
- **Doctor `signing`** inspects the `lhd` named in the installed service definition, else the `lhd` next to `lh`; parsing of `codesign -d -v` lives in `lh-platform::signing`. An unsigned `lhd` is treated like an ad-hoc one; if codesign fails, the check warns only when the service is installed. Placed after `service`.
