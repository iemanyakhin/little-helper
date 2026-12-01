# Tasks

## 1. Tools

- [x] 1.1 `lhd::tools`: Tool trait, registry, schema validation of arguments, output truncation at 32 KiB, untrusted data wrapping
- [x] 1.2 Built-in `time_now` (jiff, IANA tz, system default)
- [x] 1.3 Tests: time_now available, unknown tool, invalid arguments, huge output

## 2. Loop

- [x] 2.1 Runner loop: model step → tool calls → results → next step; history rebuilt from journal incl. tool calls/results; new journal event types
- [x] 2.2 Limits from `settings.yaml` (`agent.max_steps`, `max_turn_seconds`, `max_turn_tokens`), `turn_failed` class `limit`
- [x] 2.3 Parallel read-only calls, ordered results
- [x] 2.4 Tests: one tool round trip, endless tool calling, two slow reads, tool events in history, successful/failed turn journals still pass

## 3. Approvals and safety

- [x] 3.1 `approval_requested`/`approval_resolved`, `waiting_approval` status, approvals endpoint, `allow_thread` grants (rebuilt from journal), stop resolves as denied
- [x] 3.2 Untrusted-content rule for external tools
- [x] 3.3 Tests: denied write, allowed for the thread, stop while waiting, unknown call id, injection attempt blocked

## 4. Steering

- [x] 4.1 Buffer messages posted during a turn, inject before next model call with `steer_applied`; start next turn if the turn ended
- [x] 4.2 Tests: steering during tool use, queued follow-up

## 5. CLI

- [x] 5.1 Tool activity on stderr; interactive approvals in a terminal; `lh approve`
- [x] 5.2 Tests: tool call shown, approve from another terminal (non-TTY)

## 6. Verification

- [ ] 6.1 fmt, clippy `-D warnings`, `cargo test --workspace`, `openspec validate --all --strict`
- [ ] 6.2 Live: `lh chat -m chatgpt/gpt-6-luna "Который час в Москве и в Токио?"` uses `time_now` twice (parallel), answers correctly; same with an OpenRouter model
