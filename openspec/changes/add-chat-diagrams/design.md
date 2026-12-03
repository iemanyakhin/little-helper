## Context

Answers are rendered by a small Markdown subset (`src/lib/chat/markdown.tsx`) that builds React elements and never HTML strings. Projects (task projects), tasks and goals already expose dates computed by code: task `due`/`defer_until`/`estimate_min`/`completed_at`, goal `start_date`/`target`, key result `done_at`. Key results have no own target dates; the goal's target is theirs.

## Decisions

1. **Mermaid, lazily.** `mermaid` is ~2 MB of JS; it is imported with `import('mermaid')` on the first diagram, so chats without diagrams load nothing. Renders are serialized (Mermaid keeps global state).
2. **Strict and text-only.** `securityLevel: 'strict'` (Mermaid sanitizes labels with DOMPurify, no click handlers or scripts) and `htmlLabels: false` (labels are SVG text, so model text cannot inject HTML and the PNG export does not taint the canvas). The SVG Mermaid returns is placed with `innerHTML`; it is the only place the chat inserts markup and it comes from Mermaid's sanitizing renderer.
3. **Theme from tokens.** Mermaid's color math (khroma) does not read `oklch()`, so the component reads the token CSS variables (`--lh-bg-surface`, `--lh-text-primary`, `--lh-accent-solid`, …) and converts them to hex (`oklchToHex`) for `theme: 'base'` `themeVariables`. It re-renders when `data-theme` changes or the OS scheme changes under «system».
4. **Streaming.** A ```mermaid block is drawn only when its closing fence has arrived and the answer is not streaming; until then it is an ordinary code block (no flicker of parse errors).
5. **Export.** SVG: the rendered markup with an XML header. PNG: the SVG drawn on a canvas at 2× with the surface color behind it. In the app (`window.__TAURI__`) the command `save_export {name, contents, base64}` writes `~/Downloads/<name>` (a free name: `name (2).svg`), reveals it in Finder and returns the path; the name is reduced to safe characters and the extension must be `svg` or `png`. In a browser (dev, tests) an `<a download>` is clicked. No dialog plugin: one fixed folder keeps the permission surface small.
6. **`diagram_data` computes, the model formats.** `crates/lhd/src/diagrams.rs` is pure (inputs: project/goal, items, today, zone, language) and tested with a fixed date. Bars of tasks:
   - done: from `defer_until` (or the creation date) to the completion date;
   - open with a due date in the past: a one-day bar on the due date, status `overdue`;
   - open with a due date: from `defer_until`, else from `max(today, due − estimate days + 1)`, to the due date;
   - open without a due date: from `defer_until` or today for `ceil(estimate / 8 h)` days (at least one), status `planned`.
   `someday`, `reference` and `trashed` items are left out. Milestones: a goal's target (for a project: targets of goals that link it), key results at the goal target (done ones at their `done_at`). The Mermaid source uses `dateFormat YYYY-MM-DD` with exclusive end dates (end + 1 day), tags `done`, `active`, `crit` (overdue) and `milestone`, and titles without the characters Mermaid treats as syntax (`:`, `;`, `#`, brackets, line breaks).
7. **Telegram** gets a note after each complete ```mermaid block, in the interface language; rendering PNG in the service (resvg) is V4.

## Risks

- Mermaid's bundle grows the app; it is a separate chunk loaded on demand.
- Mermaid's own layout may overflow narrow chats; the diagram scrolls horizontally inside its frame.
- Models may still write dates themselves; the prompt and the tool description ask them to use `diagram_data` and quote its source.
