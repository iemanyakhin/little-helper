## 1. Platform sandbox

- [x] 1.1 `Policy`: `workdir_read_only`, `readable` (read-limited mode with `system_read_paths`), `cpu_seconds`, `max_file_bytes` (`shell_argv` wrapper), `deny_names` (Seatbelt regex, bwrap masks under the working folder); unit tests `read_only_shapes`, `shell_argv_wraps_limits`, `secret_names_are_denied`
- [x] 1.2 Host tests `read_only_mode_reads_workdir_and_writes_only_tmp`, `read_only_mode_denies_network_and_secrets`, `limits_wrapper_keeps_the_command_text` (Seatbelt locally; bwrap in Linux CI)

## 2. Tools and loop

- [x] 2.1 `shell_read` (risk `read`, untrusted output, 20 s, PATH with Homebrew, helpers in the description); `shell_run` gets `deny_names` and steers inspection to `shell_read`; tests `shell_read_is_a_read_tool_with_untrusted_output`, `shell_read_denies_writes_network_and_secrets`
- [x] 2.2 `Tool::asks_in` + agent loop: read calls that ask run sequentially with approval; `approval_requested.reason` (catalog `approval.reason.untrusted`, `approval.reason.project_shell_read`); test `shell_read_needs_no_approval_after_untrusted_result_but_shell_run_asks`
- [x] 2.3 Project policies `policy.shell_read`, `policy.shell_run_network` in `lh-projects::manifest` (`find_up`, only tighten, fail closed); tests `shell_policies`, `project_policy_shell_read_ask`, `project_policy_turns_shell_run_network_off`

## 3. Desktop app

- [x] 3.1 Approval card: command in the title (truncated), details with working folder, reason line; collapsed tool line with the command; Vitest `shell tool line shows the command…`, `shell approval card…` (format.test.ts), Playwright `e2e/approvals.spec.ts` (scenarios «Shell command card with reason», «Shell tool line shows the command»)
- [x] 3.2 Preview app rebuilt from fc37d6f (clean worktree: `scripts/build-dev.sh`, `npm run build`, `cargo build -p lh-desktop`) and copied to `~/Applications/LittleHelperPreview/lh-desktop`

## 4. Live check

- [x] 4.1 Scratch daemon (temp `LH_HOME`, memory secret store, mock model) with a documents project holding a small XLSX: `shell_read` with `unzip -p` reads the budget without approval cards
  - 2026-12-02 21:07 MSK, lhd from b6557f1 on `127.0.0.1:38592`, `LH_HOME=/tmp/lh-live/home`, roots `[/tmp/lh-live/docs]`; mock chat-completions model (Python, scripted: `shell_read unzip -p budget.xlsx xl/sharedStrings.xml`, then `…/sheet1.xml`, then an answer); folder `/tmp/lh-live/docs/Поездка` with `budget.xlsx` (Перелёт 900, Отель 700, Итого =SUM 1600) adopted via `POST /v1/workspaces/adopt` (`.lh/project.yaml` written).
  - Thread «Какой итоговый бюджет поездки?»: journal `user_message, turn_started, tool_call shell_read, tool_result (exit 0, sharedStrings XML), tool_call shell_read, tool_result (exit 0, sheet XML with 900/700/1600), assistant_message (data block), turn_finished` — **0 approval_requested**.
  - With `policy.shell_read: ask` added to the project's `.lh/project.yaml`: the first `shell_read` journals `approval_requested` with reason «В настройках проекта чтение командами требует подтверждения (policy.shell_read: ask).» and details `command: unzip -p budget.xlsx xl/sharedStrings.xml / workdir: …/Поездка (read-only) / network: denied / timeout: 20 s / sandbox: Seatbelt`. Scratch daemon, mock and temp folder removed afterwards.
- [x] 4.2 Steps for the user (after `lh service update`, which the user runs; one Keychain approval per item): in the documents project thread ask again «Какой итоговый бюджет поездки?» with ChatGPT. Expect: lines «Посмотрел командой: unzip -p …» (or `textutil`/`pdftotext`) and **no approval cards** for reading; if the model still picks `shell_run`, the card title shows the command and, after a file was read, the reason «После чтения файла или страницы каждое внешнее действие подтверждается…». Optional: `policy.shell_read: ask` in `.lh/project.yaml` brings a card with the policy reason.
  - Result (2026-12-03, user, checklist §4): XLSX in the project's `inbox/`, «какой итог в таблице?» → answer with «Лист1!B4», no approval cards.
