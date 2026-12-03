# Little Helper

Личный ИИ-помощник, который живёт на вашем Mac. Ядро — один демон на Rust (`lhd`), к нему подключаются desktop-приложение, CLI `lh`, Telegram-бот и другие агенты через MCP. Помощник не привязан к провайдеру моделей: облачные (ChatGPT по подписке, OpenAI, Anthropic, Kimi, OpenRouter) и локальные (Ollama) модели работают через один интерфейс. Память, задачи и документы хранятся локально, а модель выбираете вы. macOS в приоритете, Linux поддерживается (демон и CLI).

> [!WARNING]
> **Ранняя разработка.** Большая часть этапов Ф0–Ф6 уже в `main`, идёт ручная приёмка. Готовых сборок нет: приложение собирается из исходников (см. «Быстрый старт»). Хранить в нём важные данные пока рано.

[English summary](#english)

## Что умеет

- **Чат с инструментами и подтверждениями.** Агент читает файлы, ищет в памяти и документах, пишет файлы и запускает команды. Любое изменение данных он сначала показывает карточкой с диффом и ждёт вашего решения. Под ответом видно, какие факты из памяти он использовал.
- **Память с источниками.** Факты о вас и ваших правилах («в отчётах — ГОСТ 7.32») хранятся локально. У каждого факта есть источник и история изменений, а автоматически найденные факты сначала попадают в очередь на подтверждение. Резервная копия — в ваш git-репозиторий. Через MCP память доступна Claude Code, Codex и Cursor (только чтение, без приватных фактов).
- **Сегодня, Входящие, Действия** (модуль «Продуктивность и цели», включается по желанию). Мысль записывается одной строкой в приложении, из CLI (`lh capture`) или из Telegram. Агент разбирает её на следующие действия с контекстом и сроком, а запись из двух дел делит на две карточки. Утренняя сводка учитывает календарь (EventKit или CalDAV). Есть напоминания и еженедельный обзор.
- **Даты считает код, а не модель.** Модель только выделяет выражение («после обеда в пятницу»), дату вычисляет детерминированный движок на Rust. На наборе из 621 фразы (RU/EN) правила покрывают 609 случаев со 100% точностью, а полный конвейер с облачной моделью даёт 617/621 = 99,4% ([`evals/`](evals/README.md), [ADR 0003](docs/adr/0003-local-model-temporal-extraction.md)).
- **Цели.** Цель разбирается по фреймворку (WOOP, OKR, SMART, «Планирование проекта»). У каждой цели есть следующий шаг, прогресс по ключевым результатам и дата рефлексии.
- **Проекты и поиск по документам.** Проекты — это папки с собственной памятью, создаются из шаблонов. Индекс (tantivy) ищет по XLSX, DOCX, PPTX, PDF и заметкам и указывает точное место: `Лист1!A4`, «слайд 2», «строка 3».
- **Правка офисных файлов.** Типизированные операции для XLSX, DOCX и PPTX. Перед записью агент показывает дифф, после записи сохраняется версия, правку можно откатить. Незатронутые части файла остаются байт-в-байт.
- **Расширения.** Навыки в формате `SKILL.md` (Claude Code, Codex, Hermes), подключение MCP-серверов, маршрутизация моделей по классам задач с дневным и месячным бюджетом. Задачи по коду выполняются через Codex app-server.
- **Вход через ChatGPT.** Модели OpenAI доступны по вашей подписке ChatGPT через официальный OAuth для open-source-приложений (`lh login chatgpt`), без отдельного API-ключа.

## Как это выглядит

Снимки сделаны на демо-данных: люди, задачи и файлы в них вымышлены. Их снимает Playwright с тестовым фейком службы — тем же, что в e2e-тестах (`npm run showcase` в `apps/desktop/ui`).

**Сегодня** — утренняя сводка, календарь, следующие действия, напоминания, «Ожидаю».

![Экран «Сегодня»](docs/assets/screenshots/today-light.webp)

**Входящие** — одна запись из Telegram разделена на два действия, у каждого свой контекст и срок.

![Входящие: запись разделена на две части](docs/assets/screenshots/inbox-split-light.webp)

**Чат** — карточка подтверждения записи файла с диффом и раскрытый список «Использованы факты».

![Чат с карточкой подтверждения и использованными фактами](docs/assets/screenshots/chat-approval-light.webp)

Тот же экран в тёмной теме:

![Чат в тёмной теме](docs/assets/screenshots/chat-approval-dark.webp)

**Цели** — прогресс относительно плана, следующий шаг, дата рефлексии; цель без следующего шага помечена.

![Экран «Цели»](docs/assets/screenshots/goals-light.webp)

**Поиск по документам** — совпадения с точным местом в файле, фильтры по типу и проекту.

![Поиск по документам](docs/assets/screenshots/search-light.webp)

**Проекты** — папки с шаблоном, собственной памятью и `AGENTS.md`.

![Экран «Проекты»](docs/assets/screenshots/projects-light.webp)

**Расширения** (расширенный режим) — навыки, MCP-серверы, маршрутизация и бюджет.

![Экран «Расширения»](docs/assets/screenshots/extensions-light.webp)

## Приватность

- **Данные хранятся на вашем Mac:** память, задачи, цели, индекс документов, история чатов и настройки. Ключи и токены лежат только в Связке ключей macOS (на Linux — в Secret Service), их нет в файлах, логах и git.
- **Текст чата уходит выбранному провайдеру модели.** Если отвечает облачная модель, ей отправляются ваше сообщение, история ветки, нужные для ответа фрагменты файлов и документов, а также подходящие неприватные факты из памяти. Если модель локальная (Ollama), запрос не покидает Mac. Модель для каждой ветки видна и выбирается в окне чата.
- **Приватные факты не покидают Mac.** Факт с пометкой «приватный» отправляется только локальным моделям. Его нет в ответах MCP-клиентам, а в git-бэкап он попадает, только если вы сами включите `backup.include_private`.
- **Сеть.** Демон слушает только `127.0.0.1` и требует локальный токен. Наружу он обращается к тому, что вы настроили: провайдерам моделей, Telegram Bot API (если бот включён), календарю CalDAV, git-репозиторию бэкапа, подключённым MCP-серверам, — и к веб-страницам, которые агент открывает инструментом. Сообщения бота проходят через серверы Telegram. Телеметрии нет.

## Архитектура

```mermaid
flowchart LR
  subgraph clients["Клиенты"]
    app["Desktop<br/>Tauri 2 + React"]
    cli["CLI lh"]
    tg["Telegram-бот"]
    mcpc["Claude Code / Codex / Cursor<br/>(MCP)"]
  end
  subgraph mac["Ваш Mac"]
    lhd["lhd — демон на Rust<br/>HTTP на 127.0.0.1 + токен"]
    loop["Агентный цикл<br/>инструменты и подтверждения"]
    mem["Память<br/>SQLite + граф фактов"]
    prod["Задачи, цели, напоминания,<br/>сводка, обзор"]
    time["Движок дат (jiff)"]
    docs["Индекс документов (tantivy),<br/>чтение и правка XLSX/DOCX/PPTX"]
    os["Связка ключей, EventKit,<br/>launchd"]
    local["Локальные модели<br/>(Ollama)"]
  end
  cloud["Облачные модели<br/>ChatGPT, OpenAI, Anthropic,<br/>Kimi, OpenRouter"]
  git["Git-репозиторий бэкапа"]

  app --> lhd
  cli --> lhd
  tg -- "long polling" --> lhd
  mcpc -- "MCP (без приватных фактов)" --> lhd
  lhd --> loop --> mem
  loop --> prod
  loop --> docs
  prod --> time
  lhd --> os
  loop -- "текст чата" --> cloud
  loop -- "текст чата + приватные факты" --> local
  mem -- "бэкап без приватных фактов" --> git
```

Крейты: `lh-core`, `lh-platform` (все различия ОС), `lh-models` (один потоковый контракт поверх OpenAI Responses, Anthropic Messages и Chat Completions), `lh-memory`, `lh-time`, `lh-calendar`, `lh-projects`, `lh-index`, `lh-office`, `lh-skills`, `lh-proto` (типы API), `lh-client`, `lhd`, `lh-cli`; приложение — `apps/desktop`. Концепция и план — [`docs/concept.md`](docs/concept.md), решения — [`docs/adr/`](docs/adr/).

## Быстрый старт для разработчиков

Нужны macOS (или Linux), Rust через [rustup](https://rustup.rs) и для desktop-приложения — Node.js 22+.

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
git clone https://github.com/iemanyakhin/little-helper && cd little-helper

scripts/dev-cert.sh            # macOS, один раз: локальный сертификат «Little Helper Dev»
scripts/build-dev.sh           # cargo build lh + lhd и подпись этим сертификатом

target/debug/lh service install   # служба (launchd / systemd --user) с закреплённой копией lhd
target/debug/lh login chatgpt     # вход через ChatGPT; или: lh secret set openrouter
target/debug/lh doctor            # проверка: служба, подпись, ключи, модели
target/debug/lh chat "Привет! Что у меня сегодня?"
```

После новой сборки служба продолжает работать на старой копии `lhd`. Переключить её на новую сборку — `target/debug/lh service update`: он сам подписывает копию сертификатом «Little Helper Dev», так что хватает и обычного `cargo build`.

**Зачем свой сертификат.** Каждая ad-hoc-сборка для macOS — новая программа, поэтому Связка ключей заново спрашивает доступ к ключам, и служба зависает на этом диалоге. Сборки, подписанные «Little Helper Dev», сохраняют разрешение «Всегда разрешать». Но у самоподписанного сертификата нет Apple Team ID, поэтому после каждого `lh service update` macOS один раз спрашивает снова. Подробнее — в [`AGENTS.md`](AGENTS.md) и `openspec/changes/keychain-single-item-vault/`.

**Desktop-приложение:**

```sh
cd apps/desktop/ui && npm ci && npm run build && cd -
cargo run -p lh-desktop
```

Если служба не запущена, приложение предложит её установить: оно ищет `lhd` рядом с собой, а в debug-сборке — в `target/debug`.

**Проверки перед коммитом:**

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
openspec validate --all --strict
```

### Telegram-бот

Бот принимает записи во «Входящие», присылает утреннюю сводку и напоминания, может вести чат с агентом. Отвечает он только вашему чату, а сообщения считает недоверенными данными. Демон опрашивает Telegram сам (long polling), вебхуки и открытые порты не нужны.

1. В Telegram откройте [@BotFather](https://t.me/BotFather), выполните `/newbot` и скопируйте токен.
2. Сохраните токен: `lh secret set telegram` (ввод скрыт, токен попадёт в Связку ключей через демон).
3. Привяжите свой чат: `lh telegram pair` покажет одноразовый код на 10 минут. Отправьте боту `/start <код>`. Сообщения из других чатов бот игнорирует.
4. Проверьте: `lh telegram status` и `lh telegram test`. Чтобы сводка приходила в бот, добавьте `telegram` в `nudges.channels` (`lh settings`).

### Сборка .dmg для разработчиков

```sh
scripts/build-dmg.sh        # → dist/Little-Helper-<версия>-dev.dmg
```

Скрипт собирает release-версию `lh-desktop` через Tauri и кладёт `lh` и `lhd` внутрь приложения (`Little Helper.app/Contents/MacOS/`). Если в Связке ключей есть сертификат «Little Helper Dev», всё подписывается им, иначе — ad-hoc. Нужен Tauri CLI (`cargo install tauri-cli --version '^2' --locked`); без него скрипт вызовет `npx @tauri-apps/cli@2`.

> [!IMPORTANT]
> Этот образ **не подписан сертификатом Apple Developer и не нотаризован**. При первом запуске Gatekeeper откажется открывать приложение. Откройте его через контекстное меню: правый клик (или Control-клик) по «Little Helper» в «Программах» → «Открыть» → «Открыть». На macOS 15 и новее, если кнопки «Открыть» нет, разрешите запуск в «Системные настройки → Конфиденциальность и безопасность → Всё равно открыть». Ad-hoc-сборку приложение не установит как службу; для этого нужен сертификат «Little Helper Dev» (`scripts/dev-cert.sh`).

CLI из образа можно вызывать так: `ln -s "/Applications/Little Helper.app/Contents/MacOS/lh" ~/.local/bin/lh`.

## Статус по этапам

Этапы — из [`docs/concept.md`](docs/concept.md) §8. «В main» значит, что код и тесты влиты, CI зелёный, а ручная приёмка ещё идёт ([`docs/acceptance/`](docs/acceptance/)).

| Этап | Содержание | Статус |
|---|---|---|
| Ф0. Основа | рабочее пространство, спайки, OpenSpec | готово |
| Ф1. Ядро | провайдеры моделей, вход через ChatGPT, агентный цикл, инструменты, служба, desktop, CLI | готово |
| Ф2. Память v1 + git | факты, поиск, экран «Память», git-бэкап, память как MCP-сервер | готово |
| Ф3. Время и задачи | движок дат, входящие и разбор, действия, сводка, календарь, Telegram, напоминания | готово; живые проверки — на приёмке |
| Ф4. Проекты и поиск | проекты и шаблоны, индекс файлов, чтение офисных документов, экран «Поиск» | в main |
| Ф5. Навыки, цели, маршрутизация | цели и обзор — готово; навыки, MCP-клиент, маршрутизация и бюджет, Codex — в main | в main |
| Ф6. Правка офисных файлов | правка XLSX/DOCX/PPTX с версиями; превью через LibreOffice не проверено вживую | в main |
| Ф7. Мобильный доступ | PWA, подтверждения с телефона | не начато (Telegram уже работает) |
| Ф8. Обучение навыков | навыки из траекторий, evals | не начато |
| Ф9. Релиз | нотаризованный `.dmg`, автообновление, пакеты для Linux | не начато |

Разработка идёт по спецификациям ([OpenSpec](https://openspec.dev)): каждая функция начинается с изменения в `openspec/changes/`, и у каждого сценария есть тест. Правила — в [`AGENTS.md`](AGENTS.md).

## Товарные знаки

Getting Things Done® and GTD® are registered trademarks of the David Allen Company. WOOP® is a trademark of Gabriele Oettingen. 12 Week Year® is a trademark of Brian P. Moran, LLC. Little Helper is not affiliated with, sponsored by, or endorsed by these owners.

Названия продукта, модулей, экранов и навыков нейтральные; методики упоминаются только описательно. ChatGPT, OpenAI, Anthropic, Kimi, OpenRouter, Ollama, Telegram, macOS и другие названия принадлежат их владельцам; Little Helper с ними не связан.

## Лицензия

На выбор: [MIT](LICENSE-MIT) или [Apache-2.0](LICENSE-APACHE).

---

## English

**Little Helper** is a local-first personal AI assistant for macOS (Linux: daemon and CLI). A single Rust daemon (`lhd`) serves a Tauri desktop app, the `lh` CLI, a Telegram bot, and other agents over MCP. It is provider-independent: cloud models (your ChatGPT plan via the official Sign in with ChatGPT flow, OpenAI, Anthropic, Kimi, OpenRouter) and local models (Ollama) sit behind one interface.

- **Features:** chat with tools and approval cards (diffs before any write), memory with provenance and git backup (also shared with Claude Code, Codex, and Cursor via MCP), an opt-in productivity module (inbox, next actions, daily brief, calendar, reminders, weekly review, goals), a deterministic date engine (the model extracts, code computes: 617/621 = 99.4% on the RU/EN eval set), projects and templates, document search with exact locators, XLSX/DOCX/PPTX editing with versions, skills, MCP servers, and model routing with budgets.
- **Privacy:** your data stays on your Mac, and secrets live in the OS keychain. Chat text, plus relevant non-private memory facts and file excerpts, goes to the model provider you pick. Local models keep everything on the machine. Facts marked private are sent only to local models and are never exposed over MCP or included in the backup unless you opt in. No telemetry.
- **Status:** early development. Phases 0–6 are on `main` and under acceptance testing. There are no binary releases; build from source (see «Быстрый старт» above, or `scripts/build-dmg.sh` for an unsigned developer .dmg: right-click → Open on first launch).
- **License:** MIT or Apache-2.0. Trademarks: see above.
