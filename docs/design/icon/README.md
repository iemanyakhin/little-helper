# Иконка Little Helper (вариант A «Помощник», выбран 2026-12-02)

- `app-icon.svg` / `app-icon-1024.png` — иконка приложения (сетка macOS: квадрат 824 px со скруглением 186 px на холсте 1024, прозрачные поля). Из PNG собраны `apps/desktop/src-tauri/icons/*` командой `npx @tauri-apps/cli@2 icon app-icon-1024.png`.
- `telegram-avatar.svg` / `telegram-avatar-640.png` — аватар бота: квадрат без полей, Telegram сам обрезает его в круг. Ставится вручную: @BotFather → `/setuserpic`.
- Цвет: градиент #5A8DF6 → #2556D9 (нейтральный синий акцент дизайн-системы, `--accent-solid` oklch(55% 0.19 260)).
