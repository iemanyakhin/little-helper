## Why

The assistant's e2e run on the live service (2026-12-04, `docs/acceptance/e2e-run-2026-12-04-assistant.md`) found four problems:

1. #25 — `lh code` printed Codex's final message cut off: streamed text was appended to the last `message` event under its old `seq`, and a poller following with `?after=<seq>` never saw the rest.
2. #26 — `lh review` silently continued a review started two days earlier with that day's lists; nothing said so or offered a fresh start, and an open review never expired. Step 12.2 of the scenario expected an explicit reminder set inside quiet hours to be held, which contradicts the reminders design (it is delivered on time).
3. #27 — `lh skills add` reported a false «comes earlier in the source» for every skill of a repository whose `.claude/skills/<name>` are symlinks to `.agents/skills/<name>`: the scan followed the links and found each skill twice.
4. #28 — `/project <name>` and `lh chat --project` linked the thread to a task project (outcome) even when a workspace project (folder) of that name existed, so `files_search {"project":"current"}` failed and `lh threads --project` did not find the thread.

## What Changes

- **codex-executor**: a `message` event that grows while Codex streams moves to a new `seq`, so `GET /v1/code/jobs/{id}?after=` returns it again with the whole text.
- **cli-code**: `lh code` prints only the not yet printed part of a message event it sees again.
- **skills-registry**: a folder reached twice (a link to a skill found elsewhere in the source) is one skill, listed by its path without links; in a git source, links (folders or `SKILL.md`) that lead outside the clone are not followed and are reported as skipped.
- **weekly-review**: an open review older than 7 days is marked `abandoned` automatically (when reviews are read or started).
- **cli-review**: `lh review` that continues an open review says from which day it is and how to start over (`lh review --fresh`).
- **desktop-review**: an open review prepared on an earlier day asks «Продолжить» or «Начать заново».
- **composer-context**: `/project <name>` and `lh chat --project` resolve workspace projects first, task projects only when no workspace project matches, list the names when several match; `-` unlinks both; `lh threads --project` accepts an outcome too.
- Docs: e2e scenario steps 11.1 and 12.2 rewritten (12.2 now expects on-time delivery, by design).

## Capabilities

### Modified Capabilities
- `codex-executor`, `cli-code`, `skills-registry`, `weekly-review`, `cli-review`, `desktop-review`, `composer-context`

## Impact

`lhd` (`codex::Job::event`, `review::Reviews::{current, get, list, start}` + `STALE_DAYS`), `lh-cli` (`code`, `review`, `chat::find_project`/`link_project`, `threads::list`), `lh-skills` (`find_within`, `scan_within`, git imports bounded by the clone), `lh-core` catalog (`cli.review.continued`), desktop UI (review screen, `/project` in the composer), `docs/acceptance/e2e-scenario.md`. No API or wire type changes.
