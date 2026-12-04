## Why

CI on 2026-12-04 failed on three tests that pass on a rerun:

- `scripts/e2e-smoke.sh` (Ubuntu): `lh index status` already said «Файлов: 8», yet `lh search` found nothing («индекс ещё строится»). The index wrote a file's manifest row (what the status counts) before the batch was committed to tantivy and the reader reloaded, so a counted file was not yet searchable. The script waited for the count, not for readiness.
- `calendar::missed_notification_caught_by_the_fallback`: the live loop started the EventKit observer before scheduling the fallback re-read of a new account. The test waits for the observer, then steps the clock; when the step landed between the two, the first re-read was scheduled from the stepped clock, one interval too late, and the test timed out.
- web `mermaid-diagram.test.tsx` «Diagram rendered in an answer»: the SVG was put into the canvas in a passive effect, after the commit that showed the `role="img"` element. A test (or a user, for a frame) could see an empty diagram.

## What Changes

- `lh-index`: manifest rows of a batch are written only after the batch is committed and the reader reloaded; deleted files are dropped from the reader before their rows go. A file the status counts can be found.
- `scripts/e2e-smoke.sh`: waits for the index status API to report `"state": "idle"` and the expected file count (`lh index status --json`) instead of matching the human count.
- `lhd` calendar loop: each tick schedules the fallback re-reads before it starts the observer.
- Desktop: the diagram SVG is inserted in a layout effect, in the same commit as its canvas.

## Capabilities

### Modified Capabilities
- `file-index`: counted files are searchable.

## Impact

`crates/lh-index/src/lib.rs`, `crates/lhd/src/calendar_live.rs`, `apps/desktop/ui/src/components/lh/mermaid-diagram.tsx`, `scripts/e2e-smoke.sh`. No API or settings change.
