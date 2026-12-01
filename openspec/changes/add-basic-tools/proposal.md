## Why

The agent loop exists but has only `time_now`. To be useful in Ф1 the assistant must read and change the user's files, read web pages and run commands — safely (concept §5.3, §5.11). These are the first tools that can leak data or damage files, so access boundaries, sandboxing and approvals are part of the change, not an afterthought.

## What Changes

- File tools: `fs_list`, `fs_read`, `fs_search` (read) and `fs_write`, `fs_edit` (write), limited to configured root folders, with a fixed deny-list for secrets.
- `web_fetch` (read, untrusted output): HTTP(S) GET with size and time limits, HTML converted to text, private and loopback addresses refused.
- `shell_run` (external): runs a command in an OS sandbox — macOS Seatbelt profile, Linux bubblewrap — with no network by default, writes only inside the working folder and a temp dir, timeout and output limits.
- `lh-platform::sandbox`: one interface for both OSes; clear error when no sandbox is available (no unsandboxed fallback).
- `settings.yaml`: `tools.fs.roots`, `tools.shell.network` (default off), per-tool enable flags.
- Approvals show a diff for `fs_write`/`fs_edit` and the exact command for `shell_run`.

Out of scope: office formats (Ф4/Ф6), web search (via MCP in Ф5), code-specific tools and worktrees (Codex app-server, Ф5), persistent approval rules.

## Capabilities

### New Capabilities
- `file-tools`: roots, deny-list, read/list/search/write/edit behavior and limits.
- `web-fetch`: fetching pages safely as untrusted data.
- `shell-tool`: sandboxed command execution.
- `platform-sandbox`: the OS sandbox interface and its macOS/Linux implementations.

### Modified Capabilities
- `cli-doctor`: the check set gains `sandbox` (the availability probe of `platform-sandbox`).

The agent-loop registry and approval behavior are reused; `approval_requested` gains an optional `details` field (see design.md, Deviations).

## Impact

New tools in `lhd::tools`; `lh-platform` gains `sandbox`. New deps: `ignore` + `grep-searcher`/`grep-regex` (search), `similar` (diffs), `html2text` (web), `url`. Linux CI needs `bubblewrap` installed for sandbox tests.
