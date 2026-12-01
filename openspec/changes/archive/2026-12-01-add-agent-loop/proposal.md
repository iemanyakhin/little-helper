## Why

A turn is currently one model call. To act — read files, check the time, later edit documents and manage GTD lists — the model must call tools in a loop, and the user must stay in control of anything that changes the world (concept §5.3, §5.11). This change adds Little Helper's own provider-independent agent loop on top of `lh-models` and the thread journal.

## What Changes

- Tool registry in the daemon: name, description, JSON-schema parameters, risk class (`read`, `write`, `external`), untrusted-output flag, handler. One built-in tool here, `time_now`; real tools arrive in `add-basic-tools`.
- Agent loop per turn: model call with tools → execute requested tools → append results → call again, until the model ends the turn or a limit is hit (steps, wall time, tokens).
- Read-only tool calls in one model step run in parallel; others run one at a time in order.
- Approvals: `write` and `external` calls wait for the user (`allow`, `deny`, or `allow` for the rest of the thread); `external` calls after untrusted content in the same turn always ask, even if previously allowed for the thread.
- Steering: a message posted while a turn runs is delivered into that turn before its next model call, instead of waiting for the next turn.
- New journal events: `tool_call`, `tool_result`, `approval_requested`, `approval_resolved`, `steer_applied`; tool calls and results become part of the history sent to the model.
- API: `POST /v1/threads/{id}/approvals/{call_id}`; thread status `waiting_approval`.
- CLI: `lh chat` shows tool calls/results and asks for approvals interactively; `lh approve <thread> <call_id> allow|deny|allow-thread`.

Out of scope: file/web/shell tools and sandboxing (`add-basic-tools`), skills and MCP (Ф5), context budgeting and summarization (memory, Ф2), subagents, persistent approval rules across threads.

## Capabilities

### New Capabilities
- `agent-loop`: tool registry, the loop and its limits, parallelism, approvals, untrusted-content rule, tool output limits.

### Modified Capabilities
- `threads`: queued follow-ups become steering; journal gains tool and approval events; status gains `waiting_approval`.
- `cli-chat`: tool display and interactive approvals; `lh approve`.

## Impact

`lhd` turn runner is rewritten around the loop; new `lhd::tools` module. `lh-models` request already supports tools and tool results. Clients (desktop later) must handle the new events and approval endpoint.
