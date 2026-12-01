# Tasks

## 1. Workspace and conventions

- [x] 1.1 Root `Cargo.toml` workspace (resolver 3, edition 2024, shared deps and lints), `rust-toolchain.toml`, `rustfmt.toml`, `.gitignore`
- [x] 1.2 `AGENTS.md` with build/test commands, OpenSpec workflow and cross-platform rules; `docs/adr/0001-workspace-layout.md`

## 2. hearth-core and hearth-platform

- [x] 2.1 `hearth-core`: crate version constant and `Error` type
- [x] 2.2 `hearth-platform::paths`: pure `resolve()` for macOS/Linux defaults and `HEARTH_HOME`; `ensure_dir()` with path-bearing errors
- [x] 2.3 Tests: macOS defaults, Linux XDG defaults, `HEARTH_HOME` override, empty override ignored, directory created on demand, unwritable directory error contains path

## 3. hearth-proto and hearthd

- [x] 3.1 `hearth-proto`: `Health`, `ApiError`, `Check`/`CheckStatus`/`DoctorReport` DTOs
- [x] 3.2 `hearthd`: axum router with `GET /v1/health` and JSON 404 fallback; listen-address parsing with loopback enforcement; bind error naming the address
- [x] 3.3 Tests: health 200 with `status/api/version/os/uptime_s`; unknown route 404 JSON; non-loopback refused; port in use error

## 4. hearth CLI

- [x] 4.1 `hearth --version`, `hearth status` (exit 2 when daemon unreachable)
- [x] 4.2 `hearth doctor` with checks `os`, `data_dir`, `git`, `local_model`, `office`, `daemon` (concurrent, 2 s timeouts), human output and `--json`, exit 1 on any `fail`
- [x] 4.3 Tests: version output; doctor JSON ids; missing git → fail + exit 1 (empty PATH); unreachable local model → warn + exit 0 status semantics; status against a running in-process daemon and against nothing (exit 2)

## 5. CI and verification

- [x] 5.1 `.github/workflows/ci.yml`: fmt, clippy `-D warnings`, nextest/test on `macos-14` and `ubuntu-latest`; `openspec validate --all --strict`
- [x] 5.2 Local verification: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`, `openspec validate --strict init-workspace`; manual run of `hearthd` + `hearth status` + `hearth doctor`

## Workflow follow-up

- Archive the change with `openspec archive init-workspace` after CI is green on both OSes (needs a git remote).
