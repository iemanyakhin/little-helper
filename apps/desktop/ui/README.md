# Интерфейс desktop-приложения

React 19 + TypeScript + Vite + Tailwind 4 + компоненты в стиле shadcn/ui на Radix (ADR 0007, изменение `add-design-system`).

- Токены — только в `docs/design/tokens/tokens.json`. `npm run tokens` пересобирает `src/styles/tokens.css` и печатает таблицу контраста; `npm run build` падает, если файл устарел или контраст не проходит.
- Компоненты: `src/components/ui` (базовые), `src/components/lh` (чат и каркас окна). Галерея — страница «Компоненты» (`#/components`).
- Тема: как в системе по умолчанию, ручной выбор хранится в `localStorage` (`lh.theme`). Режим Простой/Расширенный — `useMode()` и `<Extended>` из `src/app/mode.tsx`.
- Экраны (изменение `redesign-desktop-shell`): чат, память, настройки — `src/pages`, каркас и маршруты (`#/chat`, `#/memory`, `#/settings`) — `src/app`; окно быстрого вопроса — `quick.html` (`src/quick`). Логика ленты и памяти — `src/lib/chat`, `src/lib/memory.ts` (перенесена из старых экранов вместе с тестами).
- Связь с Rust-частью — только команды Tauri (`src/lib/api.ts`). Тесты подменяют `window.__TAURI__` фейком со сценарной «службой» (`src/testing/fake-tauri.ts`); тот же фейк Playwright подставляет в собранное приложение. Вне приложения (`npm run dev`) окно покажет экран «служба не запущена».
- Старые экраны лежат без изменений в `public/legacy/` и открываются ссылкой «Старый интерфейс» (до вашего решения).

```sh
npm ci
npm run dev        # http://localhost:5173 (вне Tauri: без lhd)
npm run lint
npm test           # Vitest + тесты старых экранов (node --test)
npm run build      # dist/ — его встраивает Tauri (frontendDist)
npx playwright install webkit && npm run test:e2e   # WebKit: все экраны с CSP приложения, axe, снимки в test-results/
npm run showcase   # снимки для README (1440×900, демо-данные) в test-results/showcase/
```

Снимки в `docs/assets/screenshots/` — это PNG из `npm run showcase`, пережатые в WebP (libwebp через sharp, качество 82).

Без `npm run build` `cargo build -p lh-desktop` всё равно собирается: `build.rs` кладёт в `dist/` заглушку со старыми экранами.
