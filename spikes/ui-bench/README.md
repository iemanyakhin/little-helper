# Бенчмарк UI-спайков (ADR 0007)

`bench.mjs` гоняет продакшен-сборки `spikes/ui-react` и `spikes/ui-svelte` в Playwright WebKit (headless) и меряет процесс `com.apple.WebKit.WebContent` из сборки Playwright. Playwright берётся из `spikes/ui-react/node_modules`.

```sh
(cd ../ui-react && npm i && npm run build && npx vite preview --port 5301) &
(cd ../ui-svelte && npm i && npm run build && npx vite preview --port 5302) &
npx --prefix ../ui-react playwright install webkit
node bench.mjs react  http://localhost:5301/ 300
node bench.mjs svelte http://localhost:5302/ 300
```

Сценарии (каждый в свежем браузере): `about:blank`; пустой чат; `seed(1000)` → время до кадра, память, прокрутка вверх 600 кадров по 60 px, стрим 15 с поверх 1000 сообщений; стрим 5 минут подряд из пустого чата с замером памяти раз в минуту. Память — `vmmap -summary` («Physical footprint», как в Мониторе активности) и RSS из `ps`; «JS-куча» — грязные страницы регионов `JS VM Gigacage` + `WebKit Malloc` (приближение: `performance.memory` в WebKit нет). Кадры — интервалы `requestAnimationFrame` (`src/shared/bench.ts`). Результаты — `results-*.json` (основной прогон) и `run1-*.json` (первый прогон под нагрузкой от других сборок).
