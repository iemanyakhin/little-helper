## 1. Platform sandbox

- [x] 1.1 `Policy`: `workdir_read_only`, `readable` (read-limited mode with `system_read_paths`), `cpu_seconds`, `max_file_bytes` (`shell_argv` wrapper), `deny_names` (Seatbelt regex, bwrap masks under the working folder); unit tests `read_only_shapes`, `shell_argv_wraps_limits`, `secret_names_are_denied`
- [x] 1.2 Host tests `read_only_mode_reads_workdir_and_writes_only_tmp`, `read_only_mode_denies_network_and_secrets`, `limits_wrapper_keeps_the_command_text` (Seatbelt locally; bwrap in Linux CI)

## 2. Tools and loop

- [x] 2.1 `shell_read` (risk `read`, untrusted output, 20 s, PATH with Homebrew, helpers in the description); `shell_run` gets `deny_names` and steers inspection to `shell_read`; tests `shell_read_is_a_read_tool_with_untrusted_output`, `shell_read_denies_writes_network_and_secrets`
- [x] 2.2 `Tool::asks_in` + agent loop: read calls that ask run sequentially with approval; `approval_requested.reason` (catalog `approval.reason.untrusted`, `approval.reason.project_shell_read`); test `shell_read_needs_no_approval_after_untrusted_result_but_shell_run_asks`
- [x] 2.3 Project policies `policy.shell_read`, `policy.shell_run_network` in `lh-projects::manifest` (`find_up`, only tighten, fail closed); tests `shell_policies`, `project_policy_shell_read_ask`, `project_policy_turns_shell_run_network_off`

## 3. Desktop app

- [x] 3.1 Approval card: command in the title (truncated), details with working folder, reason line; collapsed tool line with the command; Vitest `shell tool line shows the command…`, `shell approval card…` (format.test.ts), Playwright `e2e/approvals.spec.ts` (scenarios «Shell command card with reason», «Shell tool line shows the command»)
- [ ] 3.2 Preview app rebuilt and copied to `~/Applications/LittleHelperPreview/lh-desktop`

## 4. Live check

- [ ] 4.1 Scratch daemon (temp `LH_HOME`, memory secret store, mock model) with a documents project holding a small XLSX: `shell_read` with `unzip -p` reads the budget without approval cards
- [ ] 4.2 Steps for the user (after `lh service update`): repeat «Какой итоговый бюджет поездки?» in the documents project; expect zero approval cards for reading
