# Little Helper

Личный ИИ-помощник, который живёт на вашем Mac. Ядро — один демон на Rust (`lhd`), к нему подключаются desktop-приложение, CLI `lh`, Telegram-бот и другие агенты через MCP. Помощник не привязан к провайдеру моделей: облачные (ChatGPT по подписке, OpenAI, Anthropic, Kimi, OpenRouter) и локальные (Ollama) модели работают через один интерфейс. Память, задачи, люди и документы хранятся локально, а модель выбираете вы. macOS в приоритете, Linux поддерживается (демон и CLI).

> [!WARNING]
> **Ранняя разработка.** Этапы Ф0–Ф6, UX-доработки P0/P1, голос (A0–A3) и диаграммы в чате (V0) уже в `main`, идёт ручная приёмка. Подписанных сборок нет: приложение собирается из исходников (см. «Быстрый старт»). Хранить в нём важные данные пока рано.

[English summary](#english) · [Демо-кейс: один день и одна неделя](docs/demo/demo-case.md) · [Что нового](CHANGELOG.md)

## Что умеет

- **Чат с инструментами — сначала дело, потом отмена.** Агент записывает дела, напоминания, встречи и факты сразу и показывает под ответом строки «Сделано · Отменить»; отменить можно в течение часа, из приложения, CLI (`lh undo`) или Telegram. Всё рискованное — запись файлов, команды оболочки, внешние MCP-инструменты, правка документов, смена настроек — по-прежнему ждёт вашего решения на карточке с диффом; запросы одного шага собраны в одну карточку, есть «Разрешать в этом проекте». Под ответом видно, какие факты из памяти он использовал.
- **Организация разговоров.** Разговоры сгруппированы по проектам, у разговора есть значок проекта в заголовке; закрепление, архив, удаление с отменой и поиск по названиям и тексту. У проекта своя вкладка «Разговоры» и «Новый чат» (⌘N) прямо в нём.
- **Единый поиск ⌘K.** Одна строка ищет людей, факты, разговоры, дела, цели, проекты, документы и команды; понимает запрос, набранный не в той раскладке. Отсюда же можно сразу записать мысль во «Входящие».
- **Память с источниками.** Факты о вас и ваших правилах («в отчётах — ГОСТ 7.32») хранятся локально. У каждого факта есть источник и история изменений; без явного «запомни» агент только предлагает факт, а дубль замечает до записи. Резервная копия — в ваш git-репозиторий. Через MCP память доступна Claude Code, Codex и Cursor (только чтение, без приватных фактов).
- **Люди.** Карточки людей с именами и псевдонимами, фактами, встречами и «последним контактом»; участники встреч из календаря, объединение и разделение дублей. «Подготовиться к встрече» собирает ближайшую встречу, известное о человеке, чего вы от него ждёте, и последние разговоры; для человека с пометкой «личный» сводку пишет только локальная модель.
- **Сегодня, Входящие, Дела** (модуль «Продуктивность и цели», включается по желанию). Мысль записывается одной строкой в приложении, из CLI (`lh capture`) или из Telegram. Агент разбирает её на следующие действия с контекстом и сроком, а запись из двух дел делит на две карточки. Утренняя сводка учитывает календарь.
- **Календарь вживую.** EventKit на Mac (через вспомогательный процесс `osascript`, без `unsafe` в коде, [ADR 0008](docs/adr/0008-eventkit-helper-without-unsafe.md)) и CalDAV; «Сегодня» обновляется сам, когда меняется календарь. `lh doctor` показывает, есть ли у службы доступ к календарям, а `lh calendar connect eventkit` заново запрашивает его, если macOS «забыла» разрешение после переноса службы.
- **Голос.** Микрофон в поле ввода чата и в «Записать мысль…»: одно нажатие (или ⌥Пробел в любом месте окна), и запись сама останавливается после паузы. Распознаёт whisper.cpp прямо на Mac (модель `small`, 488 МБ, скачивается по требованию; на Pro можно `medium-q5_0` — «Точнее»). Ответ читается вслух только по просьбе: кнопка «Озвучить», `/say`, «прочитай вслух», `lh say`. Читают естественные голоса Piper (Ирина, Денис, Дмитрий, Руслан; английские Amy и Lessac, ~67 МБ каждый) или системные голоса macOS. Голосовые сообщения в Telegram тоже распознаются, а под ответом есть кнопка «🔊 Ответить голосом». Из CLI: `lh listen --file запись.m4a` ([план](docs/plans/audio.md), [ADR 0009](docs/adr/0009-audio-stt-tts.md)).
- **Диаграммы в чате.** «Нарисуй Гант проекта» или «покажи цель картой»: блоки Mermaid в ответе рисуются как диаграммы (Гант, mind map, схема, временная шкала) в обеих темах, с кнопками «Код», «Копировать», SVG и PNG. Даты для Ганта и карты целей считает код (инструмент `diagram_data`), а не модель. В Telegram приходит исходник с пометкой «📊 Диаграмма — в приложении» ([план](docs/plans/visualization.md)).
- **Напоминания** — с доставкой в macOS и Telegram, с тоном и частотой из настроек.
- **Даты считает код, а не модель.** Модель только выделяет выражение («после обеда в пятницу»), дату вычисляет детерминированный движок на Rust. На наборе из 621 фразы (RU/EN) правила покрывают 609 случаев со 100% точностью, а полный конвейер с облачной моделью даёт 617/621 = 99,4% ([`evals/`](evals/README.md), [ADR 0003](docs/adr/0003-local-model-temporal-extraction.md)).
- **Цели и «Итоги недели».** Цель разбирается по фреймворку (WOOP, OKR, SMART, «Планирование проекта»): следующий шаг, прогресс по ключевым результатам, дата рефлексии. «Итоги недели» за 15 минут проводят по входящим, делам, ожиданию и целям.
- **Проекты и шаблоны.** Проект — папка с собственной памятью и `AGENTS.md`, создаётся из шаблона (документы, код и др.) или подключается существующая.
- **Чтение и поиск по документам.** Индекс (tantivy) ищет по XLSX, DOCX, PPTX, PDF и заметкам и указывает точное место: `Лист1!A4`, «слайд 2», «строка 3». Агент читает документы по тем же локаторам.
- **Правка офисных файлов.** Типизированные операции для XLSX, DOCX и PPTX. Перед записью агент показывает дифф, после записи сохраняется версия, правку можно откатить (`lh office undo` или «Отменить» в чате). Незатронутые части файла остаются байт-в-байт.
- **Telegram.** Бот принимает записи во «Входящие», присылает сводку и напоминания и ведёт чат с помощником (`? что у меня завтра`) с кнопками «Разрешить», «Отклонить», «Отменить» и «Это вопрос — ответить». Привязка — по QR-коду в настройках.
- **Расширения.** Навыки в формате `SKILL.md` (Claude Code, Codex, Hermes), подключение MCP-серверов, маршрутизация моделей по классам задач с дневным и месячным бюджетом. Задачи по коду — через Codex app-server (`lh code`).
- **Без Терминала после сборки.** Мастер первого запуска ставит службу, входит в ChatGPT или сохраняет ключ, выбирает модель и модули. Ключи моделей и бот Telegram — в «Настройки → Ключи и Telegram». Когда приложение новее службы, кнопка «Обновить службу» обновит её сама и заранее объяснит окно Связки ключей.
- **Вход через ChatGPT.** Модели OpenAI доступны по вашей подписке ChatGPT через официальный OAuth для open-source-приложений, без отдельного API-ключа.

## Как это выглядит

Снимки сделаны на демо-данных: люди, задачи и файлы в них вымышлены. Их снимает Playwright с тестовым фейком службы — тем же, что в e2e-тестах (`npm run showcase` в `apps/desktop/ui`). Интерфейс — навигация v2 с акцентом «лазурь» под цвет иконки ([ADR 0010](docs/adr/0010-accent-azure.md)).

**Мастер первого запуска** — служба, вход, модель, модули и первые запросы; окно Связки ключей объяснено до того, как macOS его покажет.

![Мастер первого запуска](docs/assets/screenshots/wizard-light.webp)

**Сегодня** — утренняя сводка, календарь, следующие действия, напоминания, «Ожидаю» и «Итоги недели».

![Экран «Сегодня»](docs/assets/screenshots/today-light.webp)

**Входящие** — одна запись из Telegram разделена на два действия, у каждого свой контекст и срок.

![Входящие: запись разделена на две части](docs/assets/screenshots/inbox-split-light.webp)

**Чат** — разговор в проекте «Отчёт» (значок проекта в заголовке): агент сделал три дела без вопросов, каждое можно отменить.

![Чат: «Сделано · Отменить» и значок проекта](docs/assets/screenshots/chat-done-light.webp)

Тот же экран в тёмной теме:

![Чат в тёмной теме](docs/assets/screenshots/chat-done-dark.webp)

**Подтверждение** — запись файла ждёт решения на карточке с диффом; раскрыт список «Использованы факты».

![Чат с карточкой подтверждения и использованными фактами](docs/assets/screenshots/chat-approval-light.webp)

**Диаграмма в чате** — Гант по датам из задач проекта; под ответом «Озвучить», в поле ввода — микрофон.

![Чат: диаграмма Ганта](docs/assets/screenshots/chat-diagram-light.webp)

**План цели** — Гант по задачам, вехам, ключевым результатам и встречам: линия «сегодня», перегруженная неделя, зависимости (предложенные помощником — пунктиром), критическая цепочка в расширенном режиме; полосу можно перетащить и отменить.

![Цель: вкладка «План»](docs/assets/screenshots/goal-plan-light.webp)

**Итоги недели → Куда ушло время** — потоки «неделя → сфера → проект → вид активности» в часах или штуках, встречи без проекта с кнопкой «Привязать».

![Итоги недели: потоки времени](docs/assets/screenshots/review-flows-light.webp)

**Проекты** — у проекта свои разговоры, «Новый чат» в нём и сведения о папке.

![Проект: вкладка «Разговоры»](docs/assets/screenshots/project-chats-light.webp)

**Люди** — карточка человека и сводка «Подготовиться к встрече».

![Карточка человека со сводкой перед встречей](docs/assets/screenshots/people-prep-light.webp)

**Поиск ⌘K** — люди, факты, разговоры, дела и команды в одной строке.

![Единый поиск ⌘K](docs/assets/screenshots/palette-light.webp)

**Цели** — прогресс относительно плана, следующий шаг, дата рефлексии; цель без следующего шага помечена.

![Экран «Цели»](docs/assets/screenshots/goals-light.webp)

**Поиск по документам** — совпадения с точным местом в файле, фильтры по типу и проекту.

![Поиск по документам](docs/assets/screenshots/search-light.webp)

**Настройки → Ключи и Telegram** — ключи моделей (значения не показываются) и привязка бота по QR-коду.

![Ключи и Telegram](docs/assets/screenshots/settings-keys-light.webp)

**Настройки → Голос** — естественные голоса Piper («Скачать», «Прослушать», «Выбрать»), голос для русского и английского, скорость, «Отправлять сразу» для диктовки.

![Настройки голоса](docs/assets/screenshots/settings-voice-light.webp)

**Расширения** (расширенный режим) — навыки, MCP-серверы, маршрутизация и бюджет.

![Экран «Расширения»](docs/assets/screenshots/extensions-light.webp)

## Приватность

- **Данные хранятся на вашем Mac:** память, люди, задачи, цели, индекс документов, версии правок, история чатов и настройки. Ключи и токены лежат только в Связке ключей macOS (одна запись-«сейф») или в Secret Service на Linux; их нет в файлах, логах и git, а приложение показывает только, задан ли ключ.
- **Облачной модели уходит то, что нужно для ответа.** Это ваше сообщение и история разговора, подходящие неприватные факты из памяти, а также результаты инструментов, которые агент вызвал в этом ходе: фрагменты файлов и документов, найденное в поиске, текст веб-страниц. Если модель локальная (Ollama), запрос не покидает Mac. Модель разговора видна и выбирается в поле ввода; проект с политикой `local-only` работает только с локальными моделями.
- **Приватное не уходит в облако.** Факт или человек с пометкой «приватный» отправляется только локальным моделям: сводку «Подготовиться к встрече» о таком человеке облачная модель не пишет. Приватного нет в ответах MCP-клиентам, а в git-бэкап оно попадает, только если вы сами включите `backup.include_private`.
- **Голос не уходит с Mac.** Речь распознаётся локально (whisper.cpp); запись декодируется в памяти и не пишется на диск, в журнал попадает только распознанный текст. Облачного распознавания и синтеза пока нет вовсе (этап A4), а проекты `local-only` не получат их и потом. Озвучивание рендерит абзацы в WAV во временной папке и удаляет их сразу после проигрывания. Текст для голоса Piper передаётся программе синтеза аргументом командной строки: около секунды, пока она работает, его видят другие процессы вашей учётной записи (на диск и в журнал он не попадает). Модели и голоса скачиваются с Hugging Face и GitHub с проверкой SHA-256.
- **Задачи по коду.** `lh code` передаёт код проекта Codex, то есть OpenAI; для проектов `local-only` он отключён.
- **Сеть.** Демон слушает только `127.0.0.1` и требует локальный токен. Наружу он обращается к тому, что вы настроили: провайдерам моделей, Telegram Bot API (если бот включён), CalDAV, git-репозиторию бэкапа, подключённым MCP-серверам, — и к веб-страницам, которые агент открывает инструментом. Всё, что бот получает и отправляет, проходит через серверы Telegram. Телеметрии нет.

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
    mem["Память и люди<br/>граф фактов (Relate, запасной — SQLite)"]
    prod["Задачи, цели, напоминания,<br/>сводка, обзор"]
    time["Движок дат (jiff)"]
    docs["Индекс документов (tantivy),<br/>чтение и правка XLSX/DOCX/PPTX"]
    os["Связка ключей, EventKit,<br/>launchd"]
    voice["Голос: whisper.cpp,<br/>Piper, say"]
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
  lhd --> voice
  loop -- "текст чата + результаты инструментов" --> cloud
  loop -- "текст чата + приватные факты" --> local
  mem -- "бэкап без приватных фактов" --> git
```

Крейты: `lh-core`, `lh-platform` (все различия ОС), `lh-models` (один потоковый контракт поверх OpenAI Responses, Anthropic Messages и Chat Completions), `lh-memory` и `lh-memory-relate` (два движка графа памяти за одним контрактом), `lh-time`, `lh-calendar`, `lh-projects`, `lh-index`, `lh-office`, `lh-skills`, `lh-voice` (декодирование аудио, whisper.cpp, определение пауз, Ogg/Opus), `lh-proto` (типы API), `lh-client`, `lhd`, `lh-cli`; приложение — `apps/desktop`. Концепция и план — [`docs/concept.md`](docs/concept.md), решения — [`docs/adr/`](docs/adr/README.md).

## Быстрый старт

Готовой подписанной сборки пока нет, поэтому Терминал нужен один раз — чтобы собрать приложение. Дальше всё настраивается в нём самом.

**1. Собрать** (macOS на Apple Silicon или Intel). Нужны Command Line Tools (`xcode-select --install`; полный Xcode и `swiftc` не нужны), [rustup](https://rustup.rs) (Rust 1.99 или новее; `rust-toolchain.toml` сам выберет stable), CMake (собирает whisper.cpp и libopus: `brew install cmake` или `uv tool install cmake`) и Node.js 22+. Первая сборка занимает несколько минут и несколько гигабайт в `target/` (вместе с тестами — до 20 ГБ; освободить место — `scripts/clean-target.sh`).

```sh
xcode-select --install   # если ещё не стоят
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
brew install cmake node
git clone https://github.com/iemanyakhin/little-helper && cd little-helper

scripts/dev-cert.sh      # один раз: локальный сертификат «Little Helper Dev»
scripts/build-dev.sh     # lh и lhd, подписанные этим сертификатом
cd apps/desktop/ui && npm ci && npm run build && cd -
cargo run -p lh-desktop  # открывает приложение
```

Вместо `cargo run` можно собрать образ `.dmg` (см. ниже) и перетащить приложение в «Программы».

**2. Пройти мастер первого запуска** (5 шагов, примерно 2 минуты):

1. **Служба** — «Установить службу». macOS один раз покажет окно Связки ключей: нажмите «Разрешать всегда».
2. **Кто отвечает** — «Войти через ChatGPT» (откроется браузер), ключ API (OpenRouter, Anthropic, OpenAI, Kimi) или локальная модель через Ollama.
3. **Модель** — модель по умолчанию; первая рабочая уже выбрана.
4. **Что включить** — «Продуктивность и цели» и календарь (окно доступа macOS тоже объяснено заранее).
5. **Попробуйте** — три первых запроса.

Мастер можно пройти заново: ⌘K → «Настроить заново». Telegram подключается в «Настройки → Ключи и Telegram»: токен от [@BotFather](https://t.me/BotFather), затем QR-код.

**3. Голос (по желанию).** При первом нажатии на микрофон приложение предложит скачать модель распознавания (488 МБ) и объяснит окно macOS про микрофон до того, как оно появится. Естественные голоса для чтения вслух скачиваются в «Настройки → Голос» (движок ~27 МБ один раз, голос ~67 МБ). Всё ложится в `~/Library/Caches/Little Helper/` (`stt/`, `tts/piper/`).

**4. Обновления.** После новой сборки служба продолжает работать на старой закреплённой копии `lhd` (`~/Library/Application Support/Little Helper/bin/lhd`). Приложение покажет «Обновить службу»; macOS один раз спросит доступ к Связке ключей — так будет, пока сборки не подписаны Apple Developer ID. Разрешения на календарь и микрофон macOS привязывает к пути программы: если путь службы изменился, `lh service install|update` об этом предупредят, а `lh doctor` покажет, есть ли доступ к календарю (вернуть его — `lh calendar connect eventkit`).

**Зачем свой сертификат.** Каждая ad-hoc-сборка для macOS — новая программа, поэтому Связка ключей заново спрашивает доступ, и служба зависает на этом диалоге. Сборки, подписанные «Little Helper Dev», сохраняют «Разрешать всегда». У самоподписанного сертификата нет Apple Team ID, поэтому после каждого обновления службы macOS спрашивает ещё раз — одно окно, потому что все секреты лежат в одной записи. Подробнее — в [`AGENTS.md`](AGENTS.md).

### Без приложения: CLI

То же из Терминала (так же работает на Linux, где служба — `systemd --user`):

```sh
target/debug/lh service install   # служба с закреплённой копией lhd
target/debug/lh login chatgpt     # вход через ChatGPT; или: lh secret set openrouter
target/debug/lh doctor            # проверка: служба, подпись, ключи, модели, календарь
target/debug/lh chat "Привет! Что у меня сегодня?"
target/debug/lh service update    # переключить службу на новую сборку
target/debug/lh listen --download # модель распознавания речи (один раз, ~488 МБ)
target/debug/lh listen --file note.m4a --capture   # голосовая заметка → «Входящие»
target/debug/lh say "Встреча в 15:00"              # прочитать вслух
```

Где что лежит на macOS: настройки (`settings.yaml`, `policy.yaml`, `codex.yaml`), база и копия службы `bin/lhd` — в `~/Library/Application Support/Little Helper/`; модели речи и голоса — в `~/Library/Caches/Little Helper/`; журналы — в `~/Library/Logs/Little Helper/`. На Linux — каталоги XDG (`~/.config/little-helper`, `~/.local/share/little-helper`, `~/.cache/little-helper`). Для проверок и тестов всё переносится в одну папку переменной `LH_HOME`.

На Linux для сборки нужны ещё `pkg-config`, `libdbus-1-dev`, `cmake`, компилятор C++ и `bubblewrap` (песочница команд); для приложения — WebKitGTK 4.1 (как в `.github/workflows/ci.yml`). Голоса на Linux: Piper (скачивается так же) или `espeak-ng`; проигрывание — `paplay`, `pw-play` или `aplay`.

**Проверки перед коммитом:**

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
openspec validate --all --strict
```

### Telegram-бот

Бот принимает записи во «Входящие», присылает утреннюю сводку и напоминания и ведёт чат с помощником: сообщение с `?` в начале — вопрос агенту. Действия агента приходят строками «✓ … » с кнопкой «Отменить», запросы на подтверждение — с кнопками «Разрешить», «Отклонить», «Разрешать сегодня». Голосовые сообщения распознаются на Mac и попадают во «Входящие» (начните со слова «вопрос» — ответит помощник); под ответами и сводкой есть кнопка «🔊 Ответить голосом», голос приходит только по нажатию, а в тихие часы — без звука. Бот отвечает только привязанному чату, голосовые из чужих чатов не скачивает и считает сообщения недоверенными данными. Демон опрашивает Telegram сам (long polling), вебхуки и открытые порты не нужны.

В приложении: «Настройки → Ключи и Telegram» → вставьте токен от [@BotFather](https://t.me/BotFather) (`/newbot`) → наведите камеру телефона на QR-код и нажмите «Запустить» в Telegram.

Из CLI:

1. `lh secret set telegram` — токен попадёт в Связку ключей через демон (ввод скрыт).
2. `lh telegram pair` покажет одноразовый код на 10 минут; отправьте боту `/start <код>`.
3. Проверьте: `lh telegram status` и `lh telegram test`. Чтобы сводка приходила в бот, добавьте `telegram` в `nudges.channels` (`lh settings`).

### Сборка .dmg для разработчиков

```sh
scripts/build-dmg.sh        # → dist/Little-Helper-<версия>-dev.dmg
```

Скрипт собирает release-версию `lh-desktop` через Tauri и кладёт `lh` и `lhd` внутрь приложения (`Little Helper.app/Contents/MacOS/`). Если в Связке ключей есть сертификат «Little Helper Dev», всё подписывается им, иначе — ad-hoc. Нужен Tauri CLI (`cargo install tauri-cli --version '^2' --locked`); без него скрипт вызовет `npx @tauri-apps/cli@2`.

> [!IMPORTANT]
> Этот образ **не подписан сертификатом Apple Developer и не нотаризован**. При первом запуске Gatekeeper откажется открывать приложение. Откройте его через контекстное меню: правый клик (или Control-клик) по «Little Helper» в «Программах» → «Открыть» → «Открыть». На macOS 15 и новее, если кнопки «Открыть» нет, разрешите запуск в «Системные настройки → Конфиденциальность и безопасность → Всё равно открыть». Ad-hoc-сборку приложение не установит как службу; для этого нужен сертификат «Little Helper Dev» (`scripts/dev-cert.sh`).

CLI из образа можно вызывать так: `ln -s "/Applications/Little Helper.app/Contents/MacOS/lh" ~/.local/bin/lh`.

## Статус по этапам

Этапы — из [`docs/concept.md`](docs/concept.md) §8, порядок дальнейшей работы — [`docs/plans/roadmap.md`](docs/plans/roadmap.md). «Готово» — код в `main`, ручная приёмка пройдена, изменения OpenSpec заархивированы. «В main» — код и тесты влиты, CI зелёный, живая проверка ещё идёт ([`docs/acceptance/`](docs/acceptance/README.md)).

| Этап | Содержание | Статус |
|---|---|---|
| Ф0. Основа | рабочее пространство, спайки, OpenSpec | готово |
| Ф1. Ядро | провайдеры моделей, вход через ChatGPT, агентный цикл, инструменты, служба, desktop, CLI | готово |
| Ф2. Память v1 + git | факты, поиск, экран «Память», git-бэкап, память как MCP-сервер | готово |
| Ф3. Время и задачи | движок дат, входящие и разбор, дела, сводка, календарь (в том числе вживую), Telegram, напоминания | готово |
| Ф4. Проекты и поиск | проекты и шаблоны, индекс файлов, чтение офисных документов, экран «Поиск» | готово |
| Ф5. Навыки, цели, маршрутизация | цели и «Итоги недели», навыки, MCP-клиент, маршрутизация и бюджет — готово; правка Codex (вход через Codex.app и модель из списка Codex) — в main, ждёт живой проверки | готово, Codex в main |
| Ф6. Правка офисных файлов | правка XLSX/DOCX/PPTX с версиями и отменой; превью через LibreOffice вживую не проверено | готово |
| «Люди» v0 | карточки людей, встречи, участники из календаря, подготовка к встрече | готово (v1 — в плане) |
| Сквозная проверка | сценарий «день с Little Helper» ([`e2e-scenario.md`](docs/acceptance/e2e-scenario.md)), `scripts/e2e-smoke.sh` в CI | в main |
| UX P0/P1 | мастер первого запуска, «Обновить службу», «Ключи и Telegram», ⌘K, организация разговоров, навигация v2, отмена вместо подтверждений, кнопки в Telegram, акцент «лазурь» | в main |
| Ф7. Мобильный доступ | телефон — пока через Telegram; PWA отложено | Telegram работает, PWA не начато |
| Аудио A0–A3 | спайк и ADR 0009, озвучивание по запросу, естественные голоса Piper, голосовой ввод в одно нажатие, голос в Telegram ([план](docs/plans/audio.md)) | в main; A4 (облачные STT/TTS) — в плане |
| Визуализация V0 | диаграммы Mermaid в чате, `diagram_data`, экспорт SVG/PNG ([план](docs/plans/visualization.md)) | в main; V1–V4 (Гант, mind map, Sankey, граф) — в плане |
| Ф8. Обучение навыков | навыки из траекторий, evals | не начато |
| Ф9. Релиз | нотаризованный `.dmg`, автообновление, пакеты для Linux | не начато |

Разработка идёт по спецификациям ([OpenSpec](https://openspec.dev)): каждая функция начинается с изменения в `openspec/changes/`, и у каждого сценария есть тест. Правила — в [`AGENTS.md`](AGENTS.md), решения — в [`docs/adr/`](docs/adr/README.md).

## Товарные знаки

Getting Things Done® and GTD® are registered trademarks of the David Allen Company. WOOP® is a trademark of Gabriele Oettingen. 12 Week Year® is a trademark of Brian P. Moran, LLC. Little Helper is not affiliated with, sponsored by, or endorsed by these owners.

Названия продукта, модулей, экранов и навыков нейтральные; методики упоминаются только описательно. ChatGPT, OpenAI, Anthropic, Kimi, OpenRouter, Ollama, Telegram, macOS и другие названия принадлежат их владельцам; Little Helper с ними не связан.

## Лицензия

На выбор: [MIT](LICENSE-MIT) или [Apache-2.0](LICENSE-APACHE).

---

## English

**Little Helper** is a local-first personal AI assistant for macOS (Linux: daemon and CLI). A single Rust daemon (`lhd`) serves a Tauri desktop app, the `lh` CLI, a Telegram bot, and other agents over MCP. It is provider-independent: cloud models (your ChatGPT plan via the official Sign in with ChatGPT flow, OpenAI, Anthropic, Kimi, OpenRouter) and local models (Ollama) sit behind one interface.

- **Features:** chat with tools where low-risk actions (tasks, reminders, notes, facts you asked to remember) run at once with a one-hour «Done · Undo», and risky ones (file writes, shell, external MCP tools, document edits, settings) wait on an approval card with a diff; conversations organised by project with pinning, archive and search; one ⌘K search over people, facts, conversations, tasks, goals, projects, documents and commands; memory with provenance and git backup (shared read-only with Claude Code, Codex and Cursor via MCP); people with meetings and a «prepare for the meeting» brief; an opt-in productivity module (inbox, next actions, daily brief, live calendar, reminders, goals, weekly review); a deterministic date engine (the model extracts, code computes: 617/621 = 99.4% on the RU/EN eval set); projects and templates; document search and reading with exact locators; XLSX/DOCX/PPTX editing with versions and undo; a Telegram chat with approve/undo buttons; voice: one-tap dictation recognized on the Mac (whisper.cpp), read-aloud on request with natural Piper voices or macOS voices, voice notes and voice replies in Telegram; Mermaid diagrams in chat (Gantt, mind map) with dates computed by code; skills, MCP servers, model routing with budgets, and coding jobs via Codex.
- **Quick start:** build from source once (Command Line Tools, rustup with Rust ≥ 1.99, CMake, Node 22+; see «Быстрый старт»), then a five-step first-run wizard installs the background service, signs in to ChatGPT or stores an API key, and picks a model and modules. Keys and Telegram pairing (QR code) live in Settings; «Update service» replaces the service from the app.
- **Privacy:** your data stays on your Mac, and secrets live in the OS keychain. A cloud model receives your message, the conversation, relevant non-private memory facts, and the output of tools the agent ran for that answer (file and document excerpts, search hits, web pages). Local models keep everything on the machine. Facts and people marked private go only to local models, are never exposed over MCP, and are left out of the backup unless you opt in. Speech is recognized on the Mac and audio is never written to disk; there are no cloud speech providers yet. Coding jobs send the project's code to OpenAI (Codex). Telegram messages pass through Telegram's servers. No telemetry.
- **Status:** early development. Phases 0–6, people v0, the UX P0/P1 work, voice (A0–A3), diagrams in chat (V0) and the Codex fix are on `main`; the older parts have passed manual acceptance, the newest await it. Next: a five-person usability test, then Gantt and mind map views and cloud speech ([roadmap](docs/plans/roadmap.md), [changelog](CHANGELOG.md)). There are no signed releases; build from source, or use `scripts/build-dmg.sh` for an unsigned developer .dmg (right-click → Open on first launch).
- **Demo:** [one day and one week with Little Helper](docs/demo/demo-case.md) (Russian).
- **License:** MIT or Apache-2.0. Trademarks: see «Товарные знаки» above.
