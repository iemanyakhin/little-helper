## 1. Desktop rendering

- [x] 1.1 `mermaid` (MIT) dependency; `diagram.html` + `src/diagram/frame.ts`: Mermaid in a hidden same-origin frame (Tauri `freezePrototype` freezes the main frame only; Mermaid's dayjs assigns `valueOf` on prototypes)
- [x] 1.2 `src/lib/diagram/mermaid.ts`: lazy frame renderer, serialized renders, `diagramTitle`, `fileStem`
- [x] 1.3 `src/lib/diagram/theme.ts`: tokens → hex (`oklchToHex`), `base` theme variables, strict, SVG text labels
- [x] 1.4 Markdown: code block language and closing fence; closed ```mermaid of a finished answer → `MermaidDiagram` (lazy component), else code
- [x] 1.5 `MermaidDiagram`: role `img` with «Диаграмма: <title>», toolbar «Код» (pressed), «Копировать», SVG, PNG; failure note «Не удалось нарисовать диаграмму»; redraw on theme change
- [x] 1.6 Export: `svgFile`, `sizedSvg`, `pngDataUrl` (2×, surface background), `saveFile` (app command or browser download)

## 2. App command

- [x] 2.1 `lh_platform::paths::downloads_dir`; `save_export {name, contents, base64}` (svg/png only, free name, reveal in Finder); permission `allow-save-export`

## 3. Agent

- [x] 3.1 `crates/lhd/src/diagrams.rs`: bar rules, Gantt and mind map of a project or goal, Mermaid sources (unit tests with a fixed date)
- [x] 3.2 Tool `diagram_data` (read, untrusted titles), registered in module `productivity`; display name in `lh-core` and `catalog.gen.json`
- [x] 3.3 System prompt `DIAGRAM_RULE`

## 4. Telegram

- [x] 4.1 `with_diagram_notes` after complete ```mermaid blocks; text `telegram.diagram_note`

## 5. Tests

- [x] 5.1 Rust: `tests/it/diagrams.rs` (`gantt_data_for_a_project`, `gantt_data_for_a_goal`, `mind_map_of_a_goal`, `unknown_diagram_subject`, `diagram_guidance_in_the_system_prompt`), `telegram_chat.rs` `diagram_in_a_telegram_answer`, unit tests in `diagrams.rs` and `telegram/chat.rs`, desktop `tests/export.rs` `export_saved_to_downloads`
- [x] 5.2 Vitest `mermaid-diagram.test.tsx`: rendered, invalid, streaming, theme, code/copy, export
- [x] 5.3 Playwright `e2e/diagrams.spec.ts`: gantt + mind map in both themes with axe; under the app CSP with a frozen main-frame prototype, PNG and SVG export

## 6. Checks

- [x] 6.1 fmt, clippy, workspace tests, `openspec validate --all --strict`, UI lint/tsc/vitest/playwright
- [ ] 6.2 Live check by the user after `lh service update`: «Нарисуй Гант проекта …» in the app draws the chart with dates from `diagram_data`; export PNG lands in Downloads; in Telegram the source arrives with «📊 Диаграмма — в приложении»
