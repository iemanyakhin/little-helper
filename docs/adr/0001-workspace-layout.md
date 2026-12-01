# ADR 0001. Структура репозитория и первые крейты

- Дата: 2026-12-01
- Статус: принято
- Изменение: `openspec/changes/init-workspace`

## Контекст

Концепция (`docs/concept.md` §5.2) описывает ~15 крейтов. Разработчик один, основная машина — MacBook Air M3 8 ГБ, Linux обязателен с этапа 0.

## Решение

1. Cargo workspace `crates/*`, edition 2024, общие версии зависимостей в корневом `Cargo.toml`, `unsafe_code = forbid`.
2. Создаются только крейты с поведением в текущем изменении: `hearth-core`, `hearth-platform`, `hearth-proto`, `hearthd`, `hearth-cli`. Остальные добавляет то изменение, которому они нужны.
3. Всё, что зависит от ОС, — в `hearth-platform`, через функции с явными входами (окружение, ОС), чтобы обе ветки тестировались на любой ОС.
4. Демон: axum на `127.0.0.1:38470`, только loopback до появления аутентификации (Ф7). Единый формат ошибок API.
5. HTTP-клиент `reqwest` 0.13 без TLS на этапе 0; TLS (rustls) включается вместе с облачными провайдерами в Ф1.
6. CI: GitHub Actions, macOS 14 (arm64) + Ubuntu, fmt + clippy `-D warnings` + тесты; отдельная проверка `openspec validate --all --strict`.
7. `spikes/` — отдельные cargo-проекты вне workspace; их выводы фиксируются в ADR 0002+.

## Последствия

- Добавить крейт = добавить папку в `crates/` (workspace подхватывает по glob).
- На dev-Mac Rust из Homebrew (1.100), в CI — stable из rustup; расхождение версий возможно, ориентир — CI.
