## Why

Live evidence (thread 01a237c0-8f52-7654-b63f-71a87da66c1d, 2026-12-02): the user asked «Какой итоговый бюджет поездки?» in a documents project. The model ran `fs_list`, then four `shell_run` calls (python3 + openpyxl, `which …`, `unzip -p … sheet1.xml`, `unzip -p … sharedStrings.xml`), and every one asked for approval, even after «Разрешить для этой ветки»: by the untrusted-content rule (agent-loop) every `external` call after an untrusted result asks, and `shell_run` is `external`. That is correct for safety but makes reading documents unusable. The card and the collapsed tool line said only «Выполнить команду», without the command, and nothing explained why «для этой ветки» did not help.

## What Changes

- **New tool `shell_read`** (risk `read`, untrusted output): a command line in the platform sandbox that can read only the OS system folders and `tools.fs.roots` (minus secret folders and secret file names), write only its per-call temp dir (the working folder is read-only), has no network, is killed after 20 s wall clock / 20 s CPU, may write files up to 64 MiB into its temp dir and returns 16 KiB per stream. It cannot change anything or send data out, so it needs no approval, also after untrusted results. `PATH` always includes `/usr/bin`, `/usr/local/bin` and `/opt/homebrew/bin`, so `textutil`, `unzip`, `pdftotext` (when installed) work; the description lists the helpers found. Proper office reading comes with `add-office-read` (Ф4 wave 2).
- **`shell_run` stays** (`external`, approval) for commands that write or need the network; both descriptions steer the model (inspection → `shell_read`, changes → `shell_run`).
- **Platform sandbox**: read-limited mode (`Policy.readable`), read-only working folder, CPU and file-size limits (`ulimit` wrapper that never re-quotes the command), secret file names denied by name (`deny_names`: Seatbelt regex; bwrap masks matching files under the working folder). `shell_run` also gets the name deny-list.
- **Approval reason**: `approval_requested.reason` (localized via the message catalog) when a call asks although it otherwise would not: the untrusted-content rule overriding `allow_thread` («После чтения файла или страницы каждое внешнее действие подтверждается — защита от подсказок в документах…»), or a project policy.
- **Project policies** in `.lh/project.yaml` `policy:` (the existing section; the brief said `policies.`): `shell_read: allow|ask` (default `allow`) and `shell_run_network: false`. They can only tighten: `shell_run_network: true` never turns network on. The nearest manifest at or above the working folder (inside the roots) applies; an invalid manifest fails closed (ask, no network).
- **Desktop app**: the approval card title and the collapsed tool line show the command (truncated to one line; the full command and the working folder in the details/expanded line); the card shows the reason.

## Capabilities

### Modified Capabilities
- `shell-tool`: `shell_read`, project policies.
- `platform-sandbox`: read-limited mode, limits, secret names.
- `agent-loop`: approval reason; read tools asking by policy.
- `desktop-app`: approval card and tool line show the command and the reason.

## Impact

`lh-platform::sandbox`, `lh-projects::manifest`, `lhd::tools::shell`, `lhd::threads`, `lh-proto` (`ApprovalRequested.reason`, additive), `lh-core` catalog, desktop UI (`view-models.ts`, `approval-card.tsx`, `strings.ts`).
