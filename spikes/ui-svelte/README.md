# Спайк: UI на Svelte 5 + shadcn-svelte (Bits UI)

Одноразовый эксперимент для ADR 0007 (`docs/adr/0007-ui-stack.md`). Не входит в cargo workspace, от него ничего не зависит. Парный спайк с тем же экраном — `spikes/ui-react`.

## Что внутри

Один экран чата, как в `docs/design/ui-research.md` §6.6–6.7:

- ответ агента стримится из мокового SSE (`src/shared/sse.ts`: настоящие байты `text/event-stream` в `ReadableStream`, токен каждые 20 мс);
- строки вызовов инструментов, свёрнутые (Bits UI Collapsible);
- карточка подтверждения: «Разрешить» / «Отклонить» / «Разрешить для этой ветки», дифф, ⌘Enter / Esc;
- палитра ⌘K (shadcn-svelte `Command` = Bits UI Command + Dialog), 21 команда, нечёткий поиск с учётом раскладки («ctujlyz» → «Сегодня»);
- светлая/тёмная тема по ОС, системный шрифт SF, синий акцент, все строки по-русски.

`src/shared/` — общий код, побайтно одинаковый в обоих спайках (`diff -r spikes/ui-react/src/shared spikes/ui-svelte/src/shared`): токены `theme.css`, строки, команды, нечёткий поиск, мок SSE, сценарий ответов, хуки для бенчмарка. Фреймворк-специфичный код — `src/chat/` (состояние — класс с рунами в `chat.svelte.ts`), `src/palette/`, `src/App.svelte`. Компоненты в `src/lib/components/ui/` сгенерированы CLI `shadcn-svelte` (стиль nova; шрифт Geist, который CLI добавляет по умолчанию, удалён — используем системный SF). Алиас `$lib` настроен в `vite.config.ts` и `tsconfig*.json`, без SvelteKit.

## Запуск

```sh
npm install
npm run dev          # http://localhost:5173
npm run check        # svelte-check
npm test             # Vitest + @testing-library/svelte (jsdom)
npx playwright install webkit
npm run test:e2e     # Playwright, WebKit, против vite preview :5302
npm run build        # dist/
```

В консоли страницы: `__lh.seed(1000)` — 1000 сообщений, `__lh.streamFor(60000)` — стримить минуту. Бенчмарк: `spikes/ui-bench/bench.mjs`.
