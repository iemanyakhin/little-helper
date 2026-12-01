# Tasks

## 1. Storage and wire types

- [ ] 1.1 Migration `0005_tasks_clarify.sql` (`task_items`, `task_projects`, `clarify_suggestions`, `clarify_examples`); `Db` queries in `store/tasks.rs`; `lh-proto` `tasks.rs` types
- [ ] 1.2 Setting `modules.productivity.clarify_model`

## 2. Clarify pipeline

- [ ] 2.1 `lhd::clarify`: prompt (now line, contexts, projects, examples, delimited item text), strict schema, validation, two-minute flag
- [ ] 2.2 Due resolution: phrase must occur in the text, reuse of the capture suggestion, `TimeCtx::resolve_text_at` (rules, then the fallback) anchored at the capture time; ambiguity with candidates, question and rule options
- [ ] 2.3 Accept (kinds → task items/projects, edits, done, remember rule, correction examples, one transaction, event), reject, batches, module and model gates
- [ ] 2.4 Unit tests: schema strictness, validation, contexts, due phrase checks, edit due parsing

## 3. API

- [ ] 3.1 Routes `POST /v1/inbox/{id}/clarify|accept|reject`, `POST /v1/inbox/clarify`, `POST /v1/inbox/accept`, `GET /v1/inbox/suggestions`, `GET /v1/tasks`, `GET /v1/projects`; `lh-client` calls
- [ ] 3.2 HTTP tests with the fake model (`crates/lhd/tests/clarify.rs`), one per scenario of `tasks-clarify`

## 4. Agent tools

- [ ] 4.1 `inbox_list`, `inbox_clarify`, `inbox_process` scoped to `productivity`
- [ ] 4.2 Tests: `tools_hidden_while_off`, `process_an_item_through_the_agent`

## 5. CLI

- [ ] 5.1 `lh inbox clarify [ID]... [--json]` (interactive loop), `lh inbox accept`, `lh inbox reject`
- [ ] 5.2 Tests (`crates/lh-cli/tests/clarify.rs`) with a scripted model, one per scenario of `cli-clarify`

## 6. Not in this change

- [ ] 6.1 Inbox screen with cards in the desktop app (track A design system)
- [ ] 6.2 Lists, "what now" filters, project review (B5); reference items into memory/documents; the agent doing two-minute actions itself

## 7. Verification

- [ ] 7.1 fmt, clippy, tests, `openspec validate --all --strict`
- [ ] 7.2 Live check with the user (morning; needs the real daemon and a real model)
