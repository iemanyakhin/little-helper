## Context

`crates/lhd/src/threads.rs` asked for every `write`/`external` call, one at a time, unless `allow_thread` was journaled for the tool. Several services already have deletion or cancel (Inbox, tasks, reminders, interactions, memory erase, office versions); none were reachable as «undo» of a chat action.

## Decisions

1. **The tool reports what it did.** `ToolCtx.done` is a sink (`DoneSink`): a tool pushes `Done { summary, op }` where `op` is a serializable `UndoOp`. Only the tool knows the ids it created and the state before (a task snapshot, the key result before a check-in), so the inverse is captured at the source instead of being reconstructed from arguments. The runner reads the sink after the call, stores `op` as JSON in `undo_log` and journals `action_done`.
2. **Which tools skip the card** is the tool's own `without_asking(args, ctx)`; the registry never lets an `always_ask` tool skip. Group A tools return `true`. `memory_remember` returns `true` unless a project-scope fact was not asked for; `memory_forget` only after an explicit «забудь». «Explicit» is a word check on the latest user message (`undo::explicit_memory_request`), which is the user's own text, never tool output — prompt injection through a page cannot make a fact without the user's words.
3. **Inverse operations refuse when the data moved on**: a task changed after the action (its `updated_at` differs), an Inbox item already processed, a reminder already delivered, a key result changed after the check-in, a fact edited after it was remembered, an office file changed after the edit. They answer 409 `undo_conflict`; the person fixes it by hand. This keeps undo from overwriting later work.
4. **Window 60 minutes** (`UNDO_WINDOW_MINUTES`). The app toast lasts 10 s, the chat line keeps «Отменить» until expiry; after that later changes may have been built on the action. Expired entries stay 7 days for the history (purge helper `purge_undo`).
5. **Batch per model step, not per turn.** Calls of one assistant answer are known together; a turn's later steps depend on earlier results, so a turn-wide card would need the model to stop. Each call keeps its own `approval_requested` (old clients still work) with `batch {id, size}`; answers are journaled as they arrive so a card can also be answered one by one. An `external` call planned without a card is asked again if an earlier call of the same batch returned untrusted content.
6. **Project grants live in the store, not the journal**, because they span threads. They apply when the thread's effective workspace is the project; revoking is `DELETE /v1/workspaces/{id}/grants/{tool}`.
7. **Forgotten fact comes back as a new version** with the same text, kind, entities, scope and flags (the engines have no «reopen»); its history shows the gap.
8. **The model hears about undo**: the next user message in the history starts with `[The user undid this action: …]`, so the model does not claim the task still exists.

## Risks

- Word check for «запомни» may miss phrasing («сохрани себе»): then the fact becomes a suggestion, which is safe.
- Clients that ignore `action_done` show nothing for group A actions; the desktop and Telegram changes add the line.
