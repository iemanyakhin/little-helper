## Context

The legacy screens (`public/legacy`, ~1 700 lines of plain JS) talk to the Rust side through Tauri commands and a `follow` channel; their logic lives in small pure modules with `node --test` tests, and their behaviour is pinned by the `desktop-app` and `memory-ui` specs and by `src-tauri/tests/commands.rs`. `add-design-system` built the React shell, tokens and components on this branch.

## Decisions

### 1. Port the logic, rewrite the views
`stream.js`, `format.js`, `memory.js`, `quickask.js` are ported to TypeScript almost line by line (`src/lib/chat/*`, `src/lib/memory.ts`) with their tests (`*.test.ts`); only the DOM code is rewritten in React. That keeps the rules that matter (seq dedup on resume, the approval card above its tool line, `usedFacts` under the turn's last answer, accept sends text only when edited) identical. Entries gained a stable `key` for React lists.

The thread view stays a mutable object (as before) inside a small external store (`src/lib/box.ts`) rendered with `useSyncExternalStore`, at most once per animation frame while streaming — copying the transcript per delta would cost what ADR 0007 measured to avoid, and the React compiler lint forbids reading refs during render.

### 2. The chat stays mounted
The chat page is hidden, not unmounted, when Memory or Settings is shown, so it keeps its single per-window `follow` (the legacy window did the same by hiding sections). The shell remembers the last chat route.

### 3. Narrow settings write
The Settings page needs module switches. Instead of a general `patch_settings` command the app gets `set_module(id, part?, enabled)`: names must be `[A-Za-z0-9_-]`, the patch is always `{"modules": {id: {part|enabled: bool}}}`, and the daemon validates the names. A compromised webview cannot widen `tools.fs.roots` or touch `mcp`/`backup`.

### 4. Tests against a fake bridge, not a mocked module
`src/testing/fake-tauri.ts` installs `window.__TAURI__` (commands + `Channel` + `event.listen`) backed by a scripted daemon with the journal/approval/stop/memory rules. The same function runs in Vitest (jsdom) and is injected by Playwright (`addInitScript`) into the production build served with the app CSP, so the real bridge code (`src/lib/api.ts`) is exercised. The Rust command layer keeps its own tests against an in-process `lhd`.

### 5. Presentation changes (no behaviour change)
- Tool-call lines show name, status and duration; the result shows on expand; raw arguments are Extended-mode only (design-system rule: Extended adds). Approval cards always show the diff or command, or the arguments when the daemon sent no details.
- Wording follows the prototypes where it differs: «Отклонить» (was «Запретить»), «Разрешить для этой ветки», memory «Исправить», «Запомнить» / «Не запоминать».
- The review queue moved into a «Предложено (N)» tab of Memory.
- The quick ask window keeps Enter = ask; the prototype's Enter = Inbox / ⌘Enter = ask comes with the capture hotkey work (B3).

### 6. Legacy kept, one link
The legacy pages stay byte-for-byte; the sidebar and ⌘K have «Старый интерфейс». `legacy/main.js` still links back to the new UI. Removal is a later change after the user approves.

## Risks
- The fake can drift from lhd. Mitigation: its rules are copied from lhd behaviour and the Rust tests cover the commands; the manual check (task 5.3) runs the real app.
- Archive order: the `design-system` delta modifies a requirement added by `add-design-system`, so that change must be archived first.
