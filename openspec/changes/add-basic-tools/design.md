## Context

`lhd::tools` has a `Tool` trait (name, spec, risk, untrusted flag, async call), schema validation, 32 KiB output cap and approvals with diffs/args in `approval_requested`. Concept §5.11 (risk classes, prompt-injection rule) and §5.12 (platform layer: Seatbelt on macOS, bubblewrap/Landlock on Linux). Dev machine: macOS 15 with `/usr/bin/sandbox-exec`; Linux CI is Ubuntu.

## Goals / Non-Goals

**Goals:** useful file/web/shell tools; defense in depth (roots + deny-list + OS sandbox + approvals + untrusted rule); identical behavior on macOS and Linux where possible.

**Non-Goals:** office formats, web search, git/worktree tooling, Windows.

## Decisions

1. **Path policy** in `lhd::tools::fs_policy`: canonicalize (follow symlinks; for new files canonicalize the parent), check roots, check deny-list (glob set via `globset`). Defaults computed from `lh-platform::paths` + home; roots that do not exist are skipped.
2. **Search** with `ignore` (walk honoring .gitignore) + `grep-regex`/`grep-searcher` (ripgrep internals) — no external `rg` dependency.
3. **Diffs** with `similar` (unified, 3 lines context), computed in the tool's `prepare()` step before approval; the agent loop gains an optional `Tool::describe_call(args) -> Option<String>` hook used to enrich `approval_requested` (backwards compatible).
4. **Backups** under `<cache>/backups/<yyyy-mm-dd>/<uuid>-<filename>`; cleanup of entries older than 7 days at daemon start.
5. **web_fetch:** `reqwest` with redirects disabled; manual redirect loop resolving each host via `tokio::net::lookup_host` and checking every address with `ip` helpers (loopback, private, link-local, ULA, unspecified, CGNAT 100.64/10); connect to the checked IP only (custom resolver) to avoid DNS rebinding. HTML → text with `html2text` (width 100).
6. **Sandbox (macOS):** Seatbelt profile generated per call: `(version 1) (deny default) (allow process*) (allow file-read*) (deny file-read* <secret subpaths>) (allow file-write* (subpath <workdir>) (subpath <tmp>) (literal "/dev/null")) (allow network* …)` only when enabled; `sandbox-exec -p <profile> /bin/sh -c <cmd>`. `sandbox-exec` is deprecated by Apple but present and used by major tools (e.g. Codex CLI); risk noted.
7. **Sandbox (Linux):** `bwrap --ro-bind / / --dev /dev --proc /proc --tmpfs /tmp --bind <workdir> <workdir> --tmpfs <each secret dir> --die-with-parent --new-session [--unshare-net]`. Probe with `bwrap --version`. CI installs `bubblewrap`; if unprivileged user namespaces are disabled on the runner, sandbox tests are skipped with a clear message (verified in CI).
8. **Process control:** spawn in a new process group; on timeout kill the group (`killpg`) — via `nix` crate minimal features or `libc`.
9. **Output:** head+tail truncation (8 KiB + 8 KiB) per stream.

## Risks / Trade-offs

- [`sandbox-exec` deprecation] → isolated behind `lh-platform::sandbox`; alternative (Endpoint Security / containers) later if Apple removes it.
- [Ubuntu runners may restrict user namespaces (AppArmor)] → tests detect and skip; documented.
- [Default roots include ~/Downloads, which can contain hostile files] → file outputs are untrusted; external actions after reading them always need approval.

## Open Questions

None blocking.
