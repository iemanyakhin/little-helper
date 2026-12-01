# Tasks

## 1. Secret timeout

- [x] 1.1 `with_timeout` wrapper in `lh-platform::secrets` (thread + channel + semaphore), `LH_SECRET_TIMEOUT_S`, error text naming the program and the Keychain approval
- [x] 1.2 Map the timeout to model error class `auth` in `lh-models` key resolution and ChatGPT token loading
- [x] 1.3 Test: keychain dialog unanswered (slow fake store, 1 s timeout)

## 2. Signing scripts

- [x] 2.1 `scripts/dev-cert.sh` (idempotent; explain prompts), `scripts/dev-sign.sh`, `scripts/build-dev.sh`
- [x] 2.2 Tests: idempotent (detect existing identity; run in CI-skipped mode when no keychain), identity missing message, same designated requirement after rebuild (macOS-only test, skipped when the identity is absent)
- [x] 2.3 `lh doctor` `signing` check; test: ad-hoc daemon as a service (fake codesign output)

## 3. Docs and verification

- [x] 3.1 AGENTS.md / README: dev build on macOS uses `scripts/build-dev.sh`; one-time `dev-cert.sh` and "Always Allow"
- [x] 3.2 fmt, clippy, tests, `openspec validate --all --strict`
- [x] 3.3 Live with the user: run `dev-cert.sh` (user enters password), `build-dev.sh`, `lh service install`, `lh chat` via the service (allow once), rebuild + re-sign, `lh service restart`, `lh chat` again without a prompt; then finish add-service-autostart task 4.2 and uninstall

  - 2026-12-01 live with the user: dev identity created, lh/lhd signed (DR `identifier "dev.littlehelper.lhd" and certificate leaf = H"7780d65f…"`), service installed, `lh chat` via the service answered; after a real recompile of lhd + re-sign + `lh service restart`, `lh chat` answered in 7 s with no Keychain prompt; `lh doctor`: service ok, signing ok. Service uninstalled afterwards.
