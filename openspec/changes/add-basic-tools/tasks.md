# Tasks

## 1. Platform sandbox

- [ ] 1.1 `lh-platform::sandbox`: policy type, environment scrubbing, availability probe
- [ ] 1.2 macOS Seatbelt profile generator + runner; Linux bwrap runner; process-group kill on timeout
- [ ] 1.3 `lh doctor` `sandbox` check
- [ ] 1.4 Tests: environment scrubbed, availability probe; write outside workdir denied, network denied, secret not readable (run on the host OS; skip with message if mechanism missing)

## 2. File tools

- [ ] 2.1 Path policy (roots, canonicalization, deny-list), `tools.fs.roots` setting with defaults
- [ ] 2.2 `fs_list`, `fs_read`, `fs_search` (ignore + grep crates)
- [ ] 2.3 `fs_write`, `fs_edit` with diff in approval, atomic write, backups + cleanup
- [ ] 2.4 Tests: escape via symlink, relative path, reading a key file inside a root, binary file, search, ambiguous edit, approval shows diff, previous version kept

## 3. Web

- [ ] 3.1 `web_fetch` with address checks per hop, pinned resolution, limits, HTML→text
- [ ] 3.2 Tests: HTML page, binary content, daemon not reachable, redirect to private network (mock servers; public-address check injectable for tests)

## 4. Shell

- [ ] 4.1 `shell_run` tool on top of the sandbox; approval shows command/workdir/network; limits and truncation
- [ ] 4.2 Tests: timeout, Linux without bubblewrap (simulated probe), plus sandbox scenarios via the tool

## 5. Verification

- [ ] 5.0 Test `only_known_types` for the `threads` spec scenario "Only known types" (added when archiving add-agent-loop): a turn with tool calls and an approval yields only listed event types

- [ ] 5.1 CI: install `bubblewrap` on Ubuntu; fmt, clippy, tests, `openspec validate --all --strict`
- [ ] 5.2 Live: `lh chat` with a real model — "найди TODO в ~/Projects/little-helper и сохрани список в ~/Documents/lh-todo.md" (search + approved write), "прочитай https://openspec.dev и кратко перескажи" (web_fetch), "запусти `cargo --version` в ~/Projects/little-helper" (approved shell)
