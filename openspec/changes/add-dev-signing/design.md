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
