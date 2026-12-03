## Why

Visualization plan V0 (`docs/plans/visualization.md`): people ask the assistant «нарисуй Гант проекта» or «покажи цель картой», and answers with dates are easier to read as a picture. Mermaid (MIT) draws gantt charts, mind maps, flowcharts and timelines from text the model can write, so the chat can show diagrams cheaply before the dedicated Gantt (V1) and mind map (V2) views. Dates in such a diagram must come from code, never from the model.

## What Changes

- Desktop chat: a fenced ```mermaid block in an assistant answer is drawn as a diagram (the `mermaid` package, loaded lazily on the first diagram), themed with the design tokens (light/dark, azure accent), `securityLevel: strict`, no HTML labels. A diagram that cannot be drawn stays a code block with a short note «Не удалось нарисовать диаграмму». A toolbar offers «Код» (show the source), copy, and export to SVG and PNG; the app saves exports to the Downloads folder through an app command and shows the file in Finder (a browser download outside the app). The diagram has an accessible name with its title, and the source is reachable through «Код».
- Agent: the system prompt says when to answer with a Mermaid diagram (gantt, mindmap, flowchart, timeline) and that dates and numbers in it come from tools; the new tool `diagram_data` (risk `read`) returns ready data computed by code for a Gantt chart or a mind map of a task project or a goal, including a Mermaid source the model can use as is.
- Telegram: an answer with a Mermaid block keeps the source as code and adds the line «📊 Диаграмма — в приложении» after it (pictures in Telegram are V4).

## Capabilities

### New Capabilities
- `chat-diagrams`: Mermaid diagrams in chat answers (desktop rendering, toolbar, export), the `diagram_data` tool and prompt guidance, the Telegram fallback.

## Impact

- `apps/desktop/ui`: `mermaid` dependency (MIT), `src/lib/chat/markdown.tsx` (code block language), `src/components/lh/mermaid-diagram.tsx`, `src/lib/diagram/*`, strings, Vitest and Playwright tests.
- `apps/desktop/src-tauri`: command `save_export` (permission `allow-save-export`), `base64` dependency (already in the workspace).
- `crates/lh-platform`: `paths::downloads_dir`.
- `crates/lhd`: `diagrams.rs` (pure Gantt/mind map computation), `tools/diagram.rs`, system prompt line, Telegram note; `crates/lh-core`: tool display name and the `telegram.diagram_note` text.
