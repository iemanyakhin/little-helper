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

## Deviations (implementation, 2026-12-01)

- **§3 hook is `Tool::prepare(args) -> Result<Option<String>, String>`**, not `describe_call -> Option<String>`. `Err` fails a `write`/`external` call at once, without an approval request: asking the user to approve a write to a protected or out-of-root path, or a shell command when no sandbox exists, would be pointless. The text goes into a new optional `details` field of `approval_requested` (absent for tools without a description, so old journals and clients are unaffected); `lh chat` prints it above the prompt and `lh thread show` under the request. The diff is computed again at execution time, so the write uses the file as it is then.
- **Per-tool enable flags** (`tools.fs.enabled`, `tools.web.enabled`, `tools.shell.enabled`, default true) are read once at daemon start, because the registry offered to the model is fixed then; `tools.fs.roots` and `tools.shell.network` are re-read on every call like other settings.
- **Seatbelt profile** (§6) needs a few more allowances than sketched to run ordinary tools (`git`, `python3`, `cargo`): `sysctl-read`, `file-ioctl` on `/dev/null` and `/dev/tty`, `pseudo-tty`, `signal (target same-sandbox)` and `mach-lookup` for `com.apple.bsd.dirhelper` and `com.apple.system.opendirectoryd.libinfo` (user temp dir and user lookup). With network allowed it also permits DNS/TLS services (`com.apple.dnssd.service`, `com.apple.trustd.agent`, `configd`). Secret paths are denied for writing as well as reading. `TMPDIR` points to the per-call temp dir.
- **bwrap** (§7) additionally uses `--unshare-pid`: with `--new-session` the command leaves bwrap's process group, so killing the group alone would miss it; with a pid namespace the whole tree dies with bwrap (`--die-with-parent`). Secret paths that are files are masked with `/dev/null`; missing ones are skipped (bwrap cannot mount over a missing path).
- **Sandbox deny-list is the secret directories only** (`lh_platform::paths::secret_dirs`). The file-name patterns (`.env`, `*.pem`, …) are enforced by the file tools but not inside the sandbox: bwrap cannot match patterns, and the shell command is shown to the user verbatim before it runs.
- **Environment scrubbing** removes names ending in `_TOKEN` or `_KEY`, containing `API_KEY`, `SECRET`, `PASSWORD`, `PASSWD`, `CREDENTIAL`, plus `SSH_AUTH_SOCK` and `GPG_AGENT_INFO`.
- **`shell_run` output is flagged untrusted** (not stated in the spec): command output can carry file or web content, so the untrusted-content rule applies after it.
- **Process-group kill** uses `nix` (feature `signal`) — `killpg` is `unsafe` in `libc` and the workspace forbids `unsafe_code`. The group is also killed after a normal exit, so background leftovers do not survive or hold the output pipes open.
- **`lh doctor` gains a `sandbox` check**, which modifies the `cli-doctor` check set; a MODIFIED delta was added (`specs/cli-doctor`).
- **`web_fetch` pinning** uses reqwest's per-client `resolve(host, addr)` with a new client per hop instead of a custom resolver; proxies are disabled (`no_proxy`) so the checked address is the one connected to.
- **CI**: besides installing `bubblewrap`, the Linux job sets `kernel.apparmor_restrict_unprivileged_userns=0` (Ubuntu 24.04 blocks unprivileged user namespaces for bwrap by default) so the sandbox tests really run; if that fails they print `SKIPPED` and pass.
