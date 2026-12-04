## Why

After `lh project rm` the project's memory facts stayed in `lh memory list` (seen in the e2e demo cleanup on 2026-12-04), and nothing offered to erase them.

## What Changes

- `DELETE /v1/workspaces/{id}?forget_memory=true` also erases every fact of the project's memory scope, every version; the answer is `{id, forgotten_facts}`. Without the flag the memory stays, as before. The project leaves the list first, so the memory export never rewrites the folder's `.lh/memory/` (the folder and its files stay, as always).
- `lh project rm <p>` asks in a terminal whether to erase the project's memory too when it has facts; `--forget-memory` / `--keep-memory` answer up front; without a terminal and a flag the memory stays and the output says so.
- App: the «Убрать из списка» dialog has a switch «Стереть и память проекта (N фактов)», off by default.

## Capabilities

### Modified Capabilities
- `projects`: remove with `forget_memory`.
- `cli-projects`: `lh project rm` offers to erase the memory.
- `desktop-projects`: the remove dialog asks.

## Impact

`lh-proto` (`WorkspaceRemoved`), `lhd` (`Workspaces::remove`, `workspaces_api::remove`), `lh-cli` (`project.rs`), desktop (`workspace_remove` takes `forgetMemory`; project page dialog).
