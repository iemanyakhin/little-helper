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

- [x] 6.1 fmt, clippy `-D warnings`, `cargo test --workspace`, `openspec validate --all --strict`
- [x] 6.2 Live: `lh chat -m chatgpt/gpt-6-luna "Который час в Москве и в Токио?"` uses `time_now` twice (parallel), answers correctly; same with an OpenRouter model
  - 6.1 (2026-12-01): fmt and clippy clean; `cargo test --workspace` 234 passed, 0 failed (1 pre-existing ignored); `openspec validate --all --strict` 11/11.
  - 6.2 (2026-12-01, real data dirs, debug `lhd`, 2 `lh chat` runs = 4 model calls): `chatgpt/gpt-6-luna` called `time_now` for Europe/Moscow and Asia/Tokyo in one step (run in parallel, 0–1 ms) and answered "В Москве сейчас 13:22, а в Токио — 19:22." (correct for 10:22 UTC). `openrouter/mistralai/mistral-nemo` made the same two calls in one step and answered correctly (in English). `lh threads` lists both; `lh thread show` shows the tool calls and results. `lhd` stopped afterwards.
