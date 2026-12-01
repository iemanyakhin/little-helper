# Интерфейс desktop-приложения

React 19 + TypeScript + Vite + Tailwind 4 + компоненты в стиле shadcn/ui на Radix (ADR 0007, изменение `add-design-system`).

- Токены — только в `docs/design/tokens/tokens.json`. `npm run tokens` пересобирает `src/styles/tokens.css` и печатает таблицу контраста; `npm run build` падает, если файл устарел или контраст не проходит.
- Компоненты: `src/components/ui` (базовые), `src/components/lh` (чат и каркас окна). Галерея — страница «Компоненты» (`#/components`).
- Тема: как в системе по умолчанию, ручной выбор хранится в `localStorage` (`lh.theme`). Режим Простой/Расширенный — `useMode()` и `<Extended>` из `src/app/mode.tsx`.
- Старые экраны лежат без изменений в `public/legacy/` и открываются из нового каркаса; окно быстрого вопроса — `legacy/quick.html`.

```sh
npm ci
npm run dev        # http://localhost:5173 (вне Tauri: без lhd)
npm run lint
npm test           # Vitest + тесты старых экранов (node --test)
npm run build      # dist/ — его встраивает Tauri (frontendDist)
npx playwright install webkit && npm run test:e2e   # дымовой тест в WebKit с CSP приложения и axe
```

Без `npm run build` `cargo build -p lh-desktop` всё равно собирается: `build.rs` кладёт в `dist/` заглушку со старыми экранами.
