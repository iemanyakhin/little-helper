# Tasks

## 1. Tools

- [ ] 1.1 `lhd::tools`: Tool trait, registry, schema validation of arguments, output truncation at 32 KiB, untrusted data wrapping
- [ ] 1.2 Built-in `time_now` (jiff, IANA tz, system default)
- [ ] 1.3 Tests: time_now available, unknown tool, invalid arguments, huge output

## 2. Loop

- [ ] 2.1 Runner loop: model step → tool calls → results → next step; history rebuilt from journal incl. tool calls/results; new journal event types
- [ ] 2.2 Limits from `settings.yaml` (`agent.max_steps`, `max_turn_seconds`, `max_turn_tokens`), `turn_failed` class `limit`
- [ ] 2.3 Parallel read-only calls, ordered results
- [ ] 2.4 Tests: one tool round trip, endless tool calling, two slow reads, tool events in history, successful/failed turn journals still pass

## 3. Approvals and safety

- [ ] 3.1 `approval_requested`/`approval_resolved`, `waiting_approval` status, approvals endpoint, `allow_thread` grants (rebuilt from journal), stop resolves as denied
- [ ] 3.2 Untrusted-content rule for external tools
- [ ] 3.3 Tests: denied write, allowed for the thread, stop while waiting, unknown call id, injection attempt blocked

## 4. Steering

- [ ] 4.1 Buffer messages posted during a turn, inject before next model call with `steer_applied`; start next turn if the turn ended
- [ ] 4.2 Tests: steering during tool use, queued follow-up

## 5. CLI

- [ ] 5.1 Tool activity on stderr; interactive approvals in a terminal; `lh approve`
- [ ] 5.2 Tests: tool call shown, approve from another terminal (non-TTY)

## 6. Verification

- [ ] 6.1 fmt, clippy `-D warnings`, `cargo test --workspace`, `openspec validate --all --strict`
- [ ] 6.2 Live: `lh chat -m chatgpt/gpt-6-luna "Который час в Москве и в Токио?"` uses `time_now` twice (parallel), answers correctly; same with an OpenRouter model
