# Спайк: UI на React 19 + shadcn/ui (Radix)

Одноразовый эксперимент для ADR 0007 (`docs/adr/0007-ui-stack.md`). Не входит в cargo workspace, от него ничего не зависит. Парный спайк с тем же экраном — `spikes/ui-svelte`.

## Что внутри

Один экран чата, как в `docs/design/ui-research.md` §6.6–6.7:

- ответ агента стримится из мокового SSE (`src/shared/sse.ts`: настоящие байты `text/event-stream` в `ReadableStream`, токен каждые 20 мс);
- строки вызовов инструментов, свёрнутые (Radix Collapsible);
- карточка подтверждения: «Разрешить» / «Отклонить» / «Разрешить для этой ветки», дифф, ⌘Enter / Esc;
- палитра ⌘K (shadcn `Command` = cmdk + Radix Dialog), 21 команда, нечёткий поиск с учётом раскладки («ctujlyz» → «Сегодня»);
- светлая/тёмная тема по ОС, системный шрифт SF, синий акцент, все строки по-русски.

`src/shared/` — общий код, побайтно одинаковый в обоих спайках (`diff -r spikes/ui-react/src/shared spikes/ui-svelte/src/shared`): токены `theme.css`, строки, команды, нечёткий поиск, мок SSE, сценарий ответов, хуки для бенчмарка. Фреймворк-специфичный код — `src/chat/`, `src/palette/`, `src/App.tsx`. Компоненты shadcn в `src/components/ui/` сгенерированы CLI (`npx shadcn init -t vite -b radix`), в `command.tsx` добавлен проброс `commandProps` (иначе `filter` не доходит до cmdk).

## Запуск

```sh
npm install
npm run dev          # http://localhost:5173
npm test             # Vitest + Testing Library (jsdom)
npx playwright install webkit
npm run test:e2e     # Playwright, WebKit, против vite preview :5301
npm run build        # dist/
```

В консоли страницы: `__lh.seed(1000)` — 1000 сообщений, `__lh.streamFor(60000)` — стримить минуту. Бенчмарк: `spikes/ui-bench/bench.mjs`.
