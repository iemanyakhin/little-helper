# ADR 0008. EventKit без `unsafe`: вспомогательный процесс osascript (JXA)

- Дата: 2026-12-03
- Статус: **принято** (решение заказчика 2026-12-03: убрать `unsafe` из нашего кода, вернуть `forbid`)
- Связано: ADR 0001 (`unsafe_code = forbid`), изменения `add-calendar-read`, `add-calendar-live-updates`, `fix-known-issues-2026-12`, `fix-acceptance-2026-12-03`

## Контекст

С `add-calendar-read` чтение EventKit шло через `objc2-event-kit` в файле `crates/lh-platform/src/calendar/eventkit_macos.rs`. Все методы этих привязок — `unsafe fn`, поэтому в `lh-platform` `forbid` был ослаблен до `deny` + `allow` на один файл: отступление от ADR 0001. Заказчик решил убрать `unsafe` из нашего кода.

## Рассмотренные варианты

1. **Безопасные обёртки в зависимости.** `objc2-event-kit` 0.3.2 (последняя) — все методы `unsafe`. Крейт `eventkit` 0.4.3 (doom-fish, 1 автор, ~1 тыс. загрузок, вышел накануне) собирает Swift-мост через `swift build` в `build.rs` (нужен Xcode/CLT на каждой сборке) и не умеет подписку на `EKEventStoreChangedNotification` — живые обновления календаря пришлось бы делать опросом. `eventkit-rs` 0.9 — CLI/MCP-сервер с tokio, rmcp, clap в зависимостях. Не подходит.
2. **Свой Swift-хелпер.** Отдельный бинарник: шаг сборки Swift, своя подпись и, вероятно, своё разрешение TCC.
3. **JXA через `/usr/bin/osascript`** (как OCR в `fix-known-issues-2026-12`). Есть в каждой macOS, без шага сборки, без `unsafe`. Мост Objective-C в JXA умеет всё нужное: статус доступа, запрос доступа, календари, события с участниками, а для уведомлений — подкласс-наблюдатель (`ObjC.registerSubclass`) и собственный главный run loop.

## Решение

Вариант 3. `lh_platform::calendar::eventkit_jxa`:

- `status`, `request`, `calendars`, `events` — короткие запуски `osascript -l JavaScript -e <программа> <команда>`; ответ — JSON, разбор на Rust (тесты на любой ОС);
- `watch` — долгоживущий хелпер: наблюдатель `EKEventStoreChangedNotification`, крутит свой run loop, печатает `ready`, затем `changed` на каждое уведомление; сам завершается, когда родитель (`lhd`) исчез; `lhd` перезапускает его через 30 с, если он упал;
- `lhd` больше не крутит главный run loop (`run_with_main_run_loop` просто запускает демон): run loop теперь у хелпера;
- в `lh-platform` снова действуют общие lint'ы workspace (`unsafe_code = forbid`) и `#![forbid(unsafe_code)]`; зависимости `objc2*`, `block2` убраны.

## Разрешение на календарь (TCC)

Хелпер — дочерний процесс `lhd`. macOS относит доступ к «ответственному» процессу (для службы — сам `lhd`), поэтому действует разрешение, уже выданное `lhd`; отдельного пункта «osascript» в «Конфиденциальность → Календари» быть не должно, а диалог при `lh calendar connect eventkit` называет `lhd`. **Не проверено вживую** (ночью нельзя показывать диалоги): шаги проверки — в `openspec/changes/fix-acceptance-2026-12-03/tasks.md`, п. 6.

## Цена

- Запуск osascript ≈ 0,1–0,2 с на каждый вызов; чтение календаря — 2 запуска (статус + события). Чтения редкие (обновление раз в 2–15 мин и по уведомлению), это приемлемо.
- Поля события читаются через мост JXA; их проверяет тест `helper_reads_event_fields` на несохранённом событии в памяти (без доступа к данным пользователя).
