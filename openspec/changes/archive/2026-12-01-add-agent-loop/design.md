## Context

`lhd` (after `add-threads`) runs one streamed model call per turn in a per-thread runner task with a command queue, journals events in SQLite and fans them out over SSE. `lh-models` supports tools (`ToolSpec`), tool calls (complete JSON args) and tool-result messages for all three protocols; live checks confirmed tool calls on OpenRouter and the ChatGPT plan route.

## Goals / Non-Goals

**Goals:** a small, testable loop; approvals that survive reconnects (they are journal events, not in-memory prompts); steering; limits; prompt-injection guard for external actions.

**Non-Goals:** concrete file/web/shell tools, sandboxing, skills/MCP, context budgeting.

## Decisions

1. **Tool trait** in `lhd::tools`: `name()`, `spec() -> ToolSpec`, `risk()`, `untrusted_output()`, `async fn call(args: Value, ctx: &ToolCtx) -> Result<String, String>`; registry is a `BTreeMap` built at daemon start. Argument validation with the `jsonschema` crate (already used by `lh-models`).
2. **`time_now`** uses `jiff` with the IANA database; default zone from `jiff::tz::TimeZone::system()`. Output JSON `{iso, weekday, tz}`; no model-side date math.
3. **Loop location:** the existing per-thread runner task drives the loop; each step = one `Client::stream` call; history is rebuilt from the journal each step (single source of truth, makes restart behavior trivial).
4. **Approvals** are futures waiting on a `oneshot` keyed by call id in the runner; the HTTP handler sends the decision. Because the request is journaled, a client that reconnects sees `approval_requested` without `approval_resolved` and can prompt again. On daemon restart, a pending approval's turn is closed as `interrupted` like any running turn.
5. **`allow_thread`** grants are kept in memory per thread and journaled in `approval_resolved`; on restart they are rebuilt from the journal.
6. **Untrusted-content rule** tracked per turn as a boolean set when any untrusted result is appended; external calls then bypass `allow_thread`. Untrusted output is wrapped: `<<<DATA source=tool:<name>>>> … <<<END DATA>>>` plus a sentence in the system prompt explaining data blocks.
7. **Steering:** the runner's command channel is polled between steps; `Post(msg)` during a turn is buffered and injected before the next model call with a `steer_applied` event. If the model answered without tool calls, the turn ends and buffered messages start the next turn (preserves the old queue behavior at turn boundaries).
8. **Limits** counted in the runner: steps, wall time (excluding approval waits), tokens from `Usage` events; defaults in `settings.yaml` under `agent:`.
9. **Testing:** a scripted fake model client (sequence of event lists, captures requests) drives deterministic loop tests; tools for tests are registered via a test-only registry builder (slow read tool, write tool, untrusted tool, external tool).

## Risks / Trade-offs

- [Rebuilding history from the journal each step costs I/O] → small for Ф1 threads; revisit with context budgeting.
- [Models that emit tool calls and text together] → text is journaled as an intermediate `assistant_message` only if non-empty; final answer is the last text.

## Implementation notes (deviations from the decisions above)

- **§1 Tool trait:** `call(&self, args, &ToolCtx) -> BoxFuture<Result<String, String>>` instead of `async fn`, so tools stay object-safe (`Arc<dyn Tool>`) without the `async-trait` crate. `Registry::with(tool)` is public (not test-only) because integration tests in `lhd` and `lh-cli` register their own tools through `Options::with_tools`.
- **§5 `allow_thread` grants** are not kept in memory: each approval check recomputes them from the journal (`approval_resolved` events carry the tool name). The journal is already read every step, so this costs nothing extra and makes restart behavior correct by construction.
- **§6 / output limit:** the journal stores the tool's own text (cut to 32 KiB), `original_bytes` and the `untrusted` flag; the truncation note and the `<<<DATA …>>>` wrapping are added when the history is built, so they are derived the same way every step and for later turns.
- **§7 Steering** happens before the 2nd and later model calls of a turn. Messages already waiting when a turn starts still start their own turns, in order (the old queue behavior at turn boundaries). A steered message's `model` is ignored; the running turn keeps its model.
- **§8 Limits:** `max_steps` and `max_turn_tokens` are checked before each model call, so a completed final answer is never thrown away; tool calls of the last allowed step are executed and journaled before the turn fails with `limit`. Wall time is enforced with a deadline during model streaming and tool execution and paused while waiting for approvals. Tokens are input + output summed over steps; `turn_finished.usage` is that sum.
- **Approvals only for runnable calls:** calls to unknown tools or with invalid arguments return an error result at once, without asking the user.
- **History for interrupted calls:** a tool call without a result (the turn was stopped, failed or interrupted mid-step) gets a synthesized error result in the history, because providers reject a tool call without an output. Messages dropped from the queue by a stop appear in the history after the stopped turn.
- **Intermediate text:** text that comes with tool calls is journaled as a non-partial `assistant_message` before the `tool_call` events; `lh chat` prints it on stdout as part of the answer and tool activity on stderr.
- **System prompt:** every model call now carries a short system prompt (assistant role, use `time_now` for dates, the data-block rule).

## Open Questions

None blocking.
