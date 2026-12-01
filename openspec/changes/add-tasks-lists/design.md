## Context

Concept §5.13 steps 3 "Organize" and 5 "Engage". B4 (`add-tasks-clarify`) created `task_items` (status `next|waiting|someday|reference|done|trashed`, contexts, project, energy, estimate, due as a `SuggestedDate` computed by code, waiting on) and `task_projects` (outcome, status `active|someday|done|dropped`) in `lh.db` (migration 5) and read-only `GET /v1/tasks`, `GET /v1/projects`. This change adds the operations on them, the list views and the "what now" ranking. Product names stay neutral (concept §11). Dates are computed by code (AGENTS.md): every date the user or the model gives is an ISO value or a phrase resolved by `lh-time` against the daemon clock.

## Decisions

1. **Storage** (migration `0006_tasks_lists.sql`, module tables kept when the module is off): `ALTER TABLE task_items ADD COLUMN defer_until TEXT` (JSON `SuggestedDate`, like `due`) and `ALTER TABLE task_projects ADD COLUMN completed_at TEXT`. Wire types gain `TaskItem.defer_until` and `Project.completed_at` (optional, so B4 payloads stay valid). Every write sets `updated_at` from the daemon clock.
2. **Dates.** `due` and `defer_until` inputs are strings: an ISO date, an ISO datetime, or a phrase resolved by the B4 `edit_due` (rules against now, user time preferences, the configured zone). An ambiguous phrase is refused with 400 `invalid_request` naming the candidates (the caller sends one of them back as an ISO value); an empty string clears. No model call is made for these inputs.
3. **Instants of a date.** A `SuggestedDate` with a date value (`2026-12-04`) means that civil day in the user's zone; a datetime value is an instant. With "now" = the daemon clock in the user's zone and "today" its civil date:
   - *deferred*: `defer_until` is a date after today, or a datetime after now;
   - *overdue*: `due` is a date before today, or a datetime before now;
   - *due today*: due date is today (datetime: same civil day, not yet past);
   - *due soon*: due date within today + 1 … today + 3;
   - an ambiguous due (candidates, no value) counts as no due date; the item carries the reason "due date to clarify".
4. **Lists** (status → list): `next` next actions, `waiting` waiting for, `someday` someday/maybe, `reference` reference, `done`, `trashed`. Moves: `POST /v1/tasks/{id}/move {list, waiting_on?}` to `next|waiting|someday|reference|trashed`; `waiting` needs a person (given or already on the item); moving a `done` item reopens it (`completed_at` cleared). `done` is reached only through complete, so every completion has a time. Moving or completing clears nothing else (contexts, due, project stay).
5. **Complete.** `POST /v1/tasks/{id}/complete` sets `done` and `completed_at`; on an item already done it changes nothing and answers the same shape (idempotent, no event). The answer includes the item's project and `project_stalled`: the project is active and has no next action left — the client (and the agent) asks for the next step right away (concept §5.15 "when an action is closed, the next one is proposed at once").
6. **Defer.** `POST /v1/tasks/{id}/defer {until}`; allowed for open items (`next`, `waiting`, `someday`); `until` empty or null clears. A deferred next action is hidden from the next-action list (unless asked with `deferred=true`) and from "what now", but still counts as the project's next action (the project is parked on purpose, not stalled).
7. **Projects.** `POST /v1/projects {outcome, status?, next_action?, context?}` creates an `active` (or `someday`) project, refusing an outcome equal (case-insensitive, trimmed) to an `active` or `someday` one with 409 `conflict`; `next_action` creates its first `next` action in the same transaction. `PATCH` changes `outcome` and `status` among `active|someday|dropped` (a done project reopens with `active`, clearing `completed_at`). `POST /v1/projects/{id}/complete {force?}` refuses with 409 while the project has `next` or `waiting` items, unless `force`, which completes them too (same transaction, same time). `DELETE` removes the project; its items stay without a project (the existing `ON DELETE SET NULL`).
8. **Stalled projects.** An `active` project with no item of status `next` (deferred ones included) is `stalled`. Shown in `GET /v1/lists/projects` (`stalled: true`, with `next_actions` and `waiting` counts), in the "what now" answer (`stalled_projects`), and by the complete answer (`project_stalled`). `someday`, `done` and `dropped` projects are never stalled.
9. **List views** (read; work with the module off):
   - `GET /v1/lists/next?context=&deferred=`: next actions grouped by context, groups sorted by name, items without a context in a last group with `context: null`; an item with two contexts is in both groups; inside a group by the ranking order (decision 10, without filters).
   - `GET /v1/lists/projects?status=active|someday|done|dropped|all` (default `active`): `{project, next_actions, waiting, stalled}`, oldest first.
   - `GET /v1/lists/waiting`: `{item, overdue}`, by follow-up date (`due`), items without one last, then oldest first.
   - `GET /v1/lists/someday`: `someday` items and `someday` projects, oldest first.
   - `GET /v1/tasks?status=&context=&project_id=` keeps the B4 shape and adds the two filters.
10. **"What now" ranking** (`GET /v1/now?context=&time=&energy=&limit=`; pure function in `lhd::lists`, tested with a fixed clock):
    - candidates: status `next`, not deferred;
    - `context` (repeatable, normalized like clarify contexts): the item has one of them, or no context at all (it can be done anywhere);
    - `time` (minutes: `15`, `15m`, `1h`, `1h30m`, `90мин`, `2ч`): `estimate_min` ≤ time; items without an estimate pass with the reason "no estimate";
    - `energy` (`low < medium < high`): the item needs at most that energy; items without energy pass;
    - order: urgency class (0 overdue, 1 due today, 2 due soon, 3 other), then due instant ascending (no due last), then `created_at` (older first), then id;
    - `limit` default 5 (concept: 3–5 actions), at most 50; the answer has `actions` (`{item, project, reasons}`), `total` (matches before the limit), the echoed filters, `now`, and `stalled_projects`;
    - `reasons` are short English tags a client can translate: `overdue since <date>`, `due today`, `due <date>`, `fits <n> min`, `no estimate`, `energy <e>`, `context <c>`, `due date to clarify`.
    Available time from the calendar is out of scope (B6/B7 pass it in later as `time`).
11. **Module gate.** Writes (create, edit, delete, complete, defer, move, project operations) answer 409 `module_disabled` while the `productivity` module is off; reads (lists, now, items, projects, events) always work (data is kept, as in B3/B4).
12. **Events.** `GET /v1/tasks/events`: SSE `tasks_changed` `{change: created|updated|deleted, kind: item|project, id, item?, project?}` after every committed write, from now on (no resume; clients re-read after reconnecting, as the Inbox channel). Clarify accept sends `created` for the new project and item.
13. **Agent tools** (scoped to `productivity`):
    - `tasks_now {context?, time?, energy?, limit?}` (read): the ranking with reasons and stalled projects;
    - `tasks_list {list: next|projects|waiting|someday, context?}` (read);
    - `task_add {title, list?, context?, project?, due?, defer_until?, energy?, estimate_min?, waiting_on?}` (write; the approval shows the exact item, with the due date computed by code);
    - `task_update {id, done?, list?, waiting_on?, defer_until?, title?, context?, project?, due?, energy?, estimate_min?}` (write; one of complete / move / defer / edit per call; the approval names the item and the change).
    Tool descriptions tell the model to pass time phrases as written; outputs that carry item text are marked untrusted (items may come from mail).
14. **CLI.** `lh actions` without filters prints next actions grouped by context (`--deferred` includes deferred ones); with `--context` (repeatable), `--time`, `--energy` or `--now` it prints the ranked "what now" list with reasons and stalled projects (`--limit`). `lh projects [--all]` marks stalled projects; `lh waiting` marks overdue ones; `lh someday`; `lh done <id>` completes and, when the project is left without a next action, says so. `--json` prints the API answer. With the module off, `lh done` exits 1 with the enable hint; list commands work.
15. **Where the code lives.** `lhd::lists` (pure: date classes, filters, order, views), `lhd::tasks` (service over the store: validation, transactions, events, module gate), `tasks_api.rs`, `tools/tasks.rs`, `store/tasks.rs`. The B4 note "B5 moves the module into `lh-tasks`" is deferred: a new crate changes `Cargo.lock` while other changes work in the same tree, and the pure part (`lists.rs`) is already free of daemon types except the wire types.

## Risks

- "No context passes every context filter" may surface items the user meant only for a place; tests pin it, and the reasons show which filter an item passed.
- Ranking without importance may feel flat when nothing is due; age as the tie-breaker keeps old items from rotting. Importance can be added as one more key later.
