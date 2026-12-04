## Context

Four independent fixes from the e2e run of 2026-12-04 (#25–#28).

## Decisions

- **#25, move the grown event to a new `seq`** instead of one event per chunk: the job keeps one `message` event per streamed message (the app and `--json` read whole messages), and a poller with `after` still receives it. Consecutive `message` events never exist (chunks join the last event only when it is a message), so a client that is still printing a message knows that a `message` event it receives is the same message grown, and prints the new tail.
- **#26, two thresholds**: `REUSE_DAYS` (3) still decides whether `start` continues or replaces; `STALE_DAYS` (7) abandons an open review nobody started over, so the app's «Обзор» screen and `lh review accept` never act on week-old lists. Expiry is lazy (on read/start), no new job. The CLI detects continuation by comparing the open review before and after `POST /v1/reviews` (no wire change). Step 12.2 was wrong, not the code: an explicit reminder set inside quiet hours is on purpose (reminders spec); holds are covered by unit tests.
- **#27, dedupe by canonical path; boundary only for git**: local folders such as `~/.claude/skills` link skills from anywhere on purpose, so only git clones are bounded (a cloned repository must not read files outside it through links). Project skills keep following links (no boundary), deduped.
- **#28, workspace first** mirrors the app's project picker (header chip). Outcomes stay reachable when no folder matches; ambiguity lists names (sorted). `lh threads --project` resolves a workspace on the server; on `not_found` it tries an outcome and filters by `project_id` on the client (no new query parameter).

## Risks

- A message event's `seq` changes while it streams; clients that key on `seq` for message identity would see a new event. Only `lh code` follows jobs today.
