# Спайк: Tauri 2 desktop + демон `lhd`

Одноразовый эксперимент (Ф0). Отдельный cargo-проект: в `Cargo.toml` есть пустой `[workspace]`, поэтому он не входит в корневой workspace. От `crates/lhd` и `crates/lh-proto` зависит по пути. Итоги и решение: `docs/adr/0005-desktop-tauri-and-daemon.md`.

## Что внутри

- `src/main.rs` — Tauri-приложение:
  - команда `health` — прокси: Rust (reqwest) вызывает `GET http://127.0.0.1:38470/v1/health`, webview получает результат через IPC. Webview сам в сеть не ходит;
  - режимы `LH_DESKTOP_MODE`: `auto` (по умолчанию: внешний демон, если отвечает, иначе встроенный), `external` (только внешний; если его нет, показывает «не запущен» и кнопку «Запустить встроенный»), `embedded` (всегда встраивать: `lhd::bind` + `lhd::serve` на задаче `tauri::async_runtime`);
  - глобальный шорткат (`tauri-plugin-global-shortcut`, по умолчанию `Alt+Shift+Space`, переопределяется `LH_CAPTURE_SHORTCUT`) открывает и скрывает окно быстрой записи 520×64 без рамки;
  - `painted` и `ui_log` пишут в stderr время первой отрисовки и то, что показывает UI. Так спайк проверяется по логам, без доступа к экрану.
- `ui/` — обычные HTML и JS без бандлера и без npm-зависимостей (`withGlobalTauri: true`). Кнопка «fetch напрямую» проверяет вариант без прокси: webview сам вызывает loopback API.
- `scripts/guarded.sh` — запускает сборку под `/usr/bin/time -l` со сторожем памяти: каждые 5 с проверяет своп и `memory_pressure` и убивает сборку при превышении порогов. `CARGO_BUILD_JOBS=2`.

## Запуск

```sh
# deps + debug-сборка (Tauri CLI для этого не нужен)
scripts/guarded.sh debug cargo build
# вариант (a): внешний демон
../../target/debug/lhd &            # или: cargo run -p lhd в корне
LH_DESKTOP_MODE=external target/debug/lh-desktop-spike
# вариант (b): демона нет -> встроенный
target/debug/lh-desktop-spike
# release .app (Tauri CLI из npm, без cargo install)
scripts/guarded.sh bundle npx -y @tauri-apps/cli@2 build --bundles app
```

Иконки сгенерированы командой `npx @tauri-apps/cli@2 icon icon-src.png -o icons`. Лишние иконки для Android, iOS и Windows Store удалены.

## Результаты (MacBook Air M3 8 ГБ, 2026-12-01)

Открыты VS Code, Codex, ChatGPT и Chrome; своп в начале 2,2 ГБ. Подробности — в ADR 0005.

| Замер | Значение |
|---|---|
| холодная debug-сборка (281 крейт, `-j2`, зависимости уже скачаны) | 63 с wall, пик RSS одного процесса 618 МиБ, пик дерева сборки ~640 МБ |
| инкрементальная debug-сборка (изменена строка в `main.rs`) | 3,7–4,0 с |
| холодная release-сборка + bundle `.app` (thin LTO, `codegen-units=1`) | 112 с wall, пик дерева сборки ~1 ГБ |
| инкрементальная release-сборка | **убита сторожем**: своп вырос 2524 → 2925 МБ на перелинковке LTO |
| размер `.app` (вместе со встроенным `lhd`) | 6,8 МБ (бинарник 6,7 МиБ) |
| RSS в простое, вариант (a) | приложение 26 МБ + WebKit (WebContent 16, GPU 17, Networking 11) ≈ 70 МБ |
| RSS в простое, вариант (b) | приложение 28 МБ (65 МБ сразу после старта) + WebKit ≈ 50–58 МБ ≈ 80 МБ |
| глобальный шорткат `⌥⇧Space` на macOS | работает, без запросов разрешений; окно создаётся за 57 мс (проверил пользователь) |
| время до первой отрисовки (от `main()`) | 0,76–1,65 с; `setup` начинается через 0,5–0,9 с |
| прямой `fetch` из webview на `http://127.0.0.1:38470` | `TypeError: Load failed`: у `lhd` нет CORS-заголовков, хотя CSP запрос разрешает. С `Access-Control-Allow-Origin` — HTTP 200, `Origin: tauri://localhost` |
