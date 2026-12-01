# Little Helper: конкуренты и карьерная ценность

*Исследование от 1 декабря 2026. Дополняет §2 [концепта](../concept.md). Числа по GitHub (звёзды, язык, лицензия, дата последнего push) взяты из GitHub REST API 1 декабря 2026 около 09:40 UTC. Остальное взято из официальной документации и статей, ссылки даны в тексте. Если факт не удалось подтвердить первоисточником, рядом стоит пометка «(не проверено)».*

---

## Коротко

1. **Сам по себе «персональный агент на Rust одним бинарником» отличием больше не является.** В этой нише уже работают ZeroClaw (33,7 тыс. звёзд), IronClaw (12,7 тыс.), Moltis (3 тыс.), OpenCrabs (1 тыс.) и LocalGPT (1,1 тыс.). Рядом с ними стоят гиганты на других стеках: OpenClaw (395 тыс., TypeScript) и Hermes Agent (267 тыс., Python). По каналам, экосистеме и сообществу Little Helper заведомо проигрывает.
2. **Настоящее отличие — в сочетании функций, которого нет ни у одного найденного open-source агента.** Это (а) детерминированный движок дат с eval-набором для RU/EN, (б) GTD и цели по фреймворкам как модуль, который включают по желанию, (в) битемпоральная память с источником каждого факта, бэкапом в git и учением восстановления, (г) офисные файлы на диске: поиск с указанием точного места и «хирургические» правки, которые проверяются корпусом файлов. На этих четырёх клиньях и стоит строить позиционирование.
3. **Совместимость с подписками — тоже клин, но иного рода.** Это «маршрутизатор, который соблюдает условия провайдеров», а не отдельная функция. OpenAI официально разрешает тратить план ChatGPT в open-source и локальных приложениях (Sign in with ChatGPT). Kimi Code разрешает только интерактивное личное использование. Anthropic запрещает собственный вход через Claude в сторонних приложениях. Google на 27 ноября 2026 запрещал использовать вход Antigravity в чужих агентах. Little Helper может честно маршрутизировать запросы по этим правилам: фоновые задачи идут через API или локальную модель.
4. **Из плана стоит убрать или отложить** WASM-плагины, маркетплейс и подпись навыков, нативные мобильные приложения, LoRA на 8 ГБ, исполнение кода через ACP и мессенджеры кроме Telegram. В каждой из этих областей лидеры уже далеко впереди. **Стоит добавить** MCP-сервер памяти: тогда память Little Helper смогут использовать Claude Code, Codex и Cursor. Ещё стоит добавить импорт памяти из ChatGPT и Claude, проверку безопасности навыков, «SOP с подтверждениями» для обзоров, режим ACP-сервера и делегирование кода в Codex app-server через тот же SIWC-токен.
5. **Для карьеры спрос есть, но язык спроса — Python.** Вакансий с «AI engineer» в названии за год стало вдвое больше ([Incumbently](https://www.incumbently.com/research/ai-engineer-jobs): +99%, 104 на 100 тыс. вакансий). В описаниях чаще всего встречаются LLM (79%), Python (76%), агенты (72%), RAG (51%), MCP (24%) и evals (21%). Rust упоминается в 2,7% всех ИТ-вакансий, из них 86% — уровня senior и выше ([Jobspective](https://jobspective.com/technologies/rust)). Поэтому проект как витрина ценен, если показывает **инженерию агентов** (evals, надёжность, безопасность, протоколы), а не «я написал это на Rust».
6. **Распространение: публичный open-source, MIT OR Apache-2.0, в режиме «витрины с ограниченной поддержкой».** Условия SIWC для open-source и локальных приложений — весомый довод против закрытой или hosted-модели: для платного или hosted-варианта нужно отдельно заполнять interest form в OpenAI. Сейчас в репозитории **нет файла LICENSE и нет README** (лицензия указана только в `Cargo.toml`). Поэтому GitHub показывает «no license», и формально код нельзя переиспользовать. Это нужно исправить первым делом.
7. **Демонстрировать стоит инженерные решения, а не «ещё одного агента».** Подходящие темы для постов: SIWC в Rust, record/replay-тесты LLM-провайдеров, даты через «модель извлекает — код считает», битемпоральная память на Relate, побайтово безопасная правка OOXML. Площадки: Хабр (русскоязычная аудитория), Show HN и r/rust (англоязычная), а также вклад в OpenSpec, Relate и rmcp.
8. **Рекомендация на 3–6 месяцев.** После Ф1 — «демо-срез» и первый технический пост. После Ф3 — первая версия для ежедневного использования и решение «продолжать публично или нет» по заранее заданным критериям (§2.6). Офисные документы (Ф6) по текущему плану выходят за горизонт в 6 месяцев. Поэтому тонкий срез «поиск с локаторами» стоит перенести раньше.

---

## Часть 1. Конкурентный функционал

### 1.1 Ландшафт на 1 декабря 2026

| Проект | Что это | Язык (GitHub) | Лицензия | Звёзды | Последний push |
|---|---|---|---|---|---|
| [OpenClaw](https://github.com/openclaw/openclaw) | Персональный ассистент в мессенджерах | TypeScript | MIT | 395 490 | 2026-12-01 |
| [Hermes Agent](https://github.com/NousResearch/hermes-agent) | Самообучающийся агент, Nous Research | Python | MIT | 267 390 | 2026-12-01 |
| [T3 Code](https://github.com/pingdotgg/t3code) | Панель управления кодинг-агентами | TypeScript | MIT | 85 540 | 2026-12-01 |
| [Goose](https://github.com/aaif-goose/goose) | Универсальный агент, AAIF / Linux Foundation | Rust | Apache-2.0 | 57 190 | 2026-12-01 |
| [bb](https://github.com/get-bb/bb) | Agent IDE, «строит сама себя» | TypeScript | MIT | 6 238 | 2026-12-01 |
| [ZeroClaw](https://github.com/zeroclaw-labs/zeroclaw) | Рантайм ассистента, один бинарник | Rust | Apache-2.0 | 33 657 | 2026-12-01 |
| [IronClaw](https://github.com/nearai/ironclaw) | «Agent OS» с упором на безопасность, NEAR AI | Rust | Apache-2.0 | 12 719 | 2026-11-09 |
| [Moltis](https://github.com/moltis-org/moltis) | Персональный ассистент, песочница | Rust | MIT | 2 991 | 2026-10-23 |
| [LocalGPT](https://github.com/localgpt-app/localgpt) | Local-first ассистент с памятью | Rust | — | 1 133 | 2026-11-23 |
| [OpenCrabs](https://github.com/opencrabs/opencrabs) | Агент: TUI, каналы, самообучение | Rust | MIT | 1 035 | 2026-12-01 |
| [Open WebUI](https://github.com/open-webui/open-webui) | Чат-оболочка для любых моделей | Svelte/Python | собственная (с брендинг-условием) | 159 942 | 2026-12-01 |
| [LibreChat](https://github.com/LibreChat-AI/LibreChat) | Чат-оболочка, агенты, MCP | TypeScript | MIT | 47 718 | 2026-12-01 |
| [Jan](https://github.com/janhq/jan) | Десктоп для локальных моделей + Jan Agent | Rust (Tauri) | (не проверено) | 46 315 | 2026-11-23 |
| [Khoj](https://github.com/khoj-ai/khoj) | «Второй мозг», self-host | Python | AGPL-3.0 | 38 308 | 2026-08-02 |
| [Mem0](https://github.com/mem0ai/mem0) | Слой памяти, OpenMemory MCP | Python | Apache-2.0 | 69 833 | 2026-11-27 |
| [Letta](https://github.com/letta-ai/letta) / [Letta Code](https://github.com/letta-ai/letta-code) | Агенты с памятью | Python / TS | Apache-2.0 | 25 607 / 3 943 | 2026-10-18 / 2026-12-01 |
| [OpenSpec](https://github.com/Fission-AI/OpenSpec) | SDD-фреймворк (используется в LH) | TypeScript | MIT | 76 135 | 2026-12-01 |
| [Relate](https://github.com/relatedb/relate) | Встраиваемая графовая БД (используется в LH) | Rust | Apache-2.0 | 586 | 2026-12-01 |
| **[Little Helper](https://github.com/manyakhinie-beep/little-helper)** | — | Rust | **нет LICENSE-файла** | 0 | 2026-12-01 |

Что важно в контексте:

- **OpenClaw** — некоммерческий фонд (OpenClaw Foundation, июль 2026). На 20 ноября 2026 в проекте было 33 канала в документации и более 3 800 контрибьюторов ([OneClickClaw, 24.11.2026](https://oneclickclaw.io/news/openclaw-turns-one)). Маркетплейс навыков ClawHub стал постоянным каналом атак на цепочку поставок. Об этом писали [Unit 42](https://unit42.paloaltonetworks.com/openclaw-ai-supply-chain-risk), [CSA](https://labs.cloudsecurityalliance.org/research/csa-research-note-openclaw-clawhub-supply-chain-risk-2026070), [VirusTotal (08.10.2026)](https://blog.virustotal.com/2026/10/from-automation-to-infection-part-iii.html) и [Snyk (09.11.2026)](https://research.snyk.io/blog/skill-analysis/).
- **Goose** с 7 апреля 2026 входит в Agentic AI Foundation при Linux Foundation ([блог Goose](https://goose-docs.ai/blog/2026/04/07/goose-moves-to-aaif/)). Там же размещены MCP, AGENTS.md и A2A ([aaif.io](https://aaif.io/about)).
- **Khoj**: основной репозиторий не обновлялся с августа. Команда выпускает новый десктопный продукт [Pipali](https://github.com/khoj-ai/pipali) (Apache-2.0, 347 звёзд).

### 1.2 Сравнительная матрица функций

Обозначения: ✅ есть · ◐ частично или с ограничениями · ✗ нет · «Фn» — в плане Little Helper (LH) на этапе n · «(н/п)» — не проверено.

#### 1.2.1 Проприетарные ассистенты и AI-продуктивность

| Функция | ChatGPT | Claude (apps + Claude Code + Cowork) | Gemini | Notion AI / Motion / Reclaim | **Little Helper** |
|---|---|---|---|---|---|
| Мульти-провайдер / локальные модели | ✗ только OpenAI | ✗ только Anthropic | ✗ только Google | ✗ | ✅ OpenAI (SIWC), Kimi, Anthropic, OpenRouter, OpenAI-совместимые локальные (Ф1, есть) |
| Подписочные логины в чужих приложениях | ✅ сам является провайдером SIWC ([docs](https://developers.openai.com/siwc)) | ✗ сторонним приложениям запрещено предлагать вход через Claude.ai ([разбор Dbggr](https://dbggr.dev/articles/claude-chatgpt-subscription-coding-tools)) | ✗ вход Antigravity в сторонних агентах запрещён на 27.11.2026 ([enjoy.dev](https://enjoy.dev/blog/gemini-plan-other-apps-december-2/)) | — | ✅ SIWC реализован и проверен вживую |
| Память и её прозрачность | ✅ сохранённые воспоминания + история чатов, «memory summary» с правкой, память только для проекта ([help](https://help.openai.com/en/articles/8590148-memory-in-chatgpt), [academy](https://openai.com/academy/projects/)) | ✅ своя память у каждого проекта ([help](https://support.claude.com/en/articles/9519177-how-can-i-create-and-manage-projects)) | ✅ память чатов, Personal Intelligence по Gmail/Photos/YouTube ([Google](https://gemini.google/overview/personal-intelligence)); просмотр и правка памяти с ноября 2026 ([Engadget, 17.11.2026](https://www.engadget.com/2315475/google-gemini-memory-summary-see-what-remembers-about-you/)) | ◐ внутри рабочего пространства | Ф2: факты с источником и датой, битемпоральность, экран «Память» |
| Бэкап / экспорт | ◐ экспорт данных аккаунта ([help](https://help.openai.com/en/articles/7260999-exporting-your-chatgpt-history-and-data)) | ◐ импорт и экспорт памяти через промпт ([help](https://support.claude.com/en/articles/12123587-import-and-export-your-memory-from-claude)) | ◐ импорт чатов из других ИИ ([blog.google](https://blog.google/innovation-and-ai/products/gemini-app/switch-to-gemini-app)) | ◐ | Ф2: git-экспорт, `lh restore`, проверка восстановления в CI |
| Проекты / шаблоны | ✅ Projects; в десктопе есть «локальные проекты» с папками ([learn](https://learn.chatgpt.com/docs/projects)) | ✅ Projects, проекты в Cowork ([help](https://support.claude.com/en/articles/14116274-organize-your-tasks-with-projects-in-claude-cowork)) | ◐ (н/п) | ✅ Notion: базы и шаблоны | Ф4: проект = папка + git, шаблоны |
| Навыки / плагины / MCP | ✅ плагины для ChatGPT и Codex ([developers](https://developers.openai.com/siwc)) | ✅ Skills (`SKILL.md`), MCP, плагины Claude Code | ◐ расширения (н/п) | ✅ Notion Custom Agents с триггерами по расписанию и событиям ([help](https://www.notion.com/help/custom-agents)); у Motion MCP нет ([AI Agent Index, 16.11.2026](https://theaiagentindex.com/agents/motion)) | Ф5: `SKILL.md`, MCP-клиент |
| Самообучение навыков | ✗ (н/п) | ◐ память, но не навыки (н/п) | ✗ (н/п) | ✗ | Ф8: навык из траектории + eval |
| GTD / задачи / цели / календарь | ◐ ChatGPT Work: агент «цель → готовый результат» ([OpenAI, 09.07.2026](https://openai.com/index/chatgpt-for-your-most-ambitious-work)) | ◐ запланированные задачи в Cowork ([help](https://support.claude.com/en/articles/13854387)) | ◐ Google Calendar/Tasks через Workspace (н/п) | ✅ Motion: ИИ-календарь, задачи, проекты, от $19/польз./мес; ✅ Reclaim (принадлежит Dropbox): ИИ-планировщик, привычки, фокус-время ([Dropbox tech, 29.09.2026](https://dropbox.tech/machine-learning/evolving-calendar-assistant-reclaim-to-be-ai-native)) | Ф3/Ф5: GTD + цели по фреймворкам, модуль включается по желанию |
| Офисные документы: правка и поиск | ✅ ChatGPT for Excel/Sheets и PowerPoint, панель внутри приложения ([Excel](https://help.openai.com/en/articles/20001063-chatgpt-for-excel-and-google-sheets), [PowerPoint](https://help.openai.com/en/articles/20001242-chatgpt-for-powerpoint)) | ✅ Claude for Microsoft 365: Excel, PowerPoint, Word, Outlook ([claude.com](https://claude.com/claude-for-microsoft-365)) | ✅ Workspace (н/п) | ◐ Notion: внутри своих страниц | Ф6: локальные файлы, локаторы, правки с диффом |
| Мобильный доступ | ✅ | ✅ Cowork на вебе, десктопе и мобильном ([help](https://support.claude.com/en/articles/15520349-use-claude-cowork-on-web-desktop-and-mobile)) | ✅ | ✅ | Ф7: PWA + Telegram |
| Мессенджеры | ✗ (н/п) | ✗ (н/п) | ✗ (н/п) | ◐ Notion: Slack | Ф3: Telegram |
| Приватность / local-first | ✗ облако | ✗ облако | ✗ облако; у Gemini для Mac есть computer use ([release notes, 19.11.2026](https://gemini.google/us/release-notes/)) | ✗ облако | ✅ данные локально, политика `local-only` |
| Язык / стек | закрыт | закрыт (Claude Code — проприетарная лицензия) | закрыт | закрыт | Rust |
| Зрелость | высокая | высокая | высокая | высокая | Ф1 из 9, 162 теста |

#### 1.2.2 Open-source агенты

| Функция | OpenClaw | Hermes Agent | bb | T3 Code | Goose | Rust-агенты (ZeroClaw / IronClaw / Moltis / OpenCrabs) | **LH** |
|---|---|---|---|---|---|---|---|
| Мульти-провайдер / локальные | ✅ (н/п по числу) | ✅ Nous Portal, OpenRouter, OpenAI, любой endpoint | ✅ через чужих агентов | ✅ через чужих агентов (Claude Code, Codex, Cursor, OpenCode, …) | ✅ более 85 провайдеров + локальные ([docs](https://goose-docs.ai/)) | ✅ ZeroClaw: около 20 провайдеров, fallback-цепочки; Moltis, OpenCrabs — тоже | ✅ |
| Подписочные логины | ✅ SIWC (open-source интеграция в [списке OpenAI](https://learn.chatgpt.com/docs/sign-in-with-chatgpt)); Kimi Code его прямо называет совместимым ([guidelines](https://www.kimi.ai/help/kimi-code/community-guidelines)); подписка Claude не покрывает OpenClaw с апреля 2026 ([TechCrunch через Dbggr](https://dbggr.dev/articles/claude-chatgpt-subscription-coding-tools)) | ✅ партнёр SIWC с оплатой из плана; есть инструкция Kimi Code для Hermes ([Kimi](https://www.kimi.com/code/docs/en)) | ✅ «bring your own subscription» | ✅ SIWC, «не перепродаёт токены» | ◐ ACP-агенты Claude Code и Codex как провайдеры | ◐ ZeroClaw: авторизация подписки Codex; OpenCrabs: подписка GitHub Copilot | ✅ SIWC |
| Память и прозрачность | ◐ markdown-файлы + «active memory» ([docs](https://docs.openclaw.ai/concepts/memory)) | ✅ память под управлением агента, FTS5-поиск по сессиям, моделирование пользователя через Honcho; плагин [relatedb-memory](https://hermes-agent.nousresearch.com/marketplace/relatedb-memory) — битемпоральная память на Relate | ✗ персональной памяти нет | ✗ | ◐ (н/п) | ◐ Moltis: SQLite + FTS + векторы; OpenCrabs: трёхуровневая память (`MEMORY.md`, дневные логи, поиск) | Ф2 |
| Бэкап / экспорт | ◐ файлы можно положить в git вручную | ◐ (н/п) | ◐ SQLite | ✗ | ✗ (н/п) | ◐ OpenCrabs: бэкап перед слиянием шаблонов | Ф2: git + restore-учение |
| Проекты / шаблоны | ◐ шаблоны агентов (н/п) | ◐ | ✅ треды и worktrees | ✅ worktrees, PR одной кнопкой | ✅ Recipes | ◐ Moltis: `moltis-projects` | Ф4 |
| Навыки / MCP | ✅ ClawHub (с проблемами безопасности) | ✅ agentskills.io, Skills Hub, MCP | ✅ плагины, индекс навыков | ◐ | ✅ более 70 MCP-расширений, MCP Apps | ✅ у всех; Moltis умеет импортировать навыки OpenClaw | Ф5 |
| Самообучение навыков | ◐ | ✅ замкнутый цикл: создание и улучшение навыков, напоминания самому себе сохранять знания ([docs](https://hermes-agent.nousresearch.com/docs)) | ✗ | ✗ | ✗ (н/п) | ◐ OpenCrabs `/evolve`, Moltis «autonomous improvement» | Ф8 |
| GTD / задачи / цели / календарь | ◐ cron, напоминания, календарь через навыки | ◐ встроенный cron с доставкой на любую платформу | ✗ | ✗ | ✗ | ◐ OpenCrabs `/goal` — это автономный цикл до выполнения задачи, а не GTD-цели; ZeroClaw: SOP-движок с подтверждениями | Ф3/Ф5 (полный GTD + цели) |
| Офис: правка + поиск | ◐ через навыки (н/п) | ? | ✗ | ✗ | ◐ через MCP | ◐ OpenCrabs: чтение PDF/DOCX/XLSX, генерация XLSX/DOCX/PDF, без хирургической правки существующих файлов | Ф6 |
| Мобильный | ◐ через мессенджеры | ◐ через мессенджеры; установка на Android | ✗ | ✅ нативные iOS и Android | ✗ | ◐ через мессенджеры | Ф7 |
| Мессенджеры | ✅ 33 канала | ✅ более 20 платформ | ✗ | ✗ | ◐ | ✅ ZeroClaw: более 30 каналов; Moltis: 8 | Ф3: только Telegram |
| Приватность / local-first | ◐ self-host | ◐ self-host, VPS, serverless | ◐ | ◐ | ✅ | ✅ IronClaw и Moltis: песочницы как главный акцент | ✅ |
| Язык | TS | Python | TS (Electron) | TS | Rust + Electron UI (н/п) | Rust | Rust |
| Лицензия | MIT | MIT | MIT | MIT | Apache-2.0 | Apache / MIT | MIT OR Apache-2.0 (только в `Cargo.toml`) |
| Зрелость | очень высокая | очень высокая | средняя | высокая | высокая | от высокой (ZeroClaw) до ранней | ранняя |

#### 1.2.3 Оболочки, локальные модели и слои памяти

| Функция | Open WebUI / LibreChat | Jan / LM Studio / Msty | Khoj (→ Pipali) | Mem0 / Letta | **LH** |
|---|---|---|---|---|---|
| Мульти-провайдер / локальные | ✅ | ✅ (локальные — главный сценарий) | ✅ | ✅ (как библиотеки) | ✅ |
| Память | ✅ Open WebUI: заметки о пользователе + векторы ([docs](https://docs.openwebui.com/features/chat-conversations/memory)) | ◐ | ✅ | ✅ Mem0: граф памяти, локальный OpenMemory MCP ([mem0](https://mem0.ai/openmemory)); Letta: MemFS, Letta Code «самоулучшается с опытом» | Ф2 |
| Навыки / MCP / агентность | ✅ Open WebUI: native agentic mode ([docs](https://docs.openwebui.com/features/extensibility/plugin/tools)); LibreChat: Agents, MCP, Skills | ✅ Jan: MCP, Jan Agent в терминале ([docs](https://www.jan.ai/docs/agent)); LM Studio: MCP с OAuth ([docs](https://lmstudio.ai/docs/integrations/mcp-remote)) | ✅ Pipali: навыки, MCP, песочница | ◐ | Ф5 |
| Документы и поиск | ✅ RAG | ✅ Msty Knowledge Stacks ([docs](https://docs.msty.ai/studio/knowledge-stacks/overview)) | ✅ поиск по своим документам | — | Ф6 (с правкой) |
| Мобильный | ◐ веб | ✅ у LM Studio есть приложение для iPhone ([блог LM Studio](https://lmstudio.ai/blog/mcp)) | ✅ (н/п) | — | Ф7 |
| Лицензия | собственная с брендинг-условием / MIT | (н/п) / закрыта / закрыта | AGPL-3.0 / Apache-2.0 | Apache-2.0 | MIT OR Apache-2.0 |

### 1.3 Где LH отличается, где на равных, где проигрывает

**Настоящие отличия (не найдены ни у одного open-source агента из матрицы):**

1. **Даты считает код, а не модель, и это проверяется eval-набором RU/EN.** У конкурентов даты лежат на модели. Исследования 2026 года показывают, что временное рассуждение LLM остаётся проблемой: [EMNLP 2026 Findings](https://aclanthology.org/2026.findings-emnlp.2149.pdf), [IWSDS 2026](https://aclanthology.org/2026.iwsds-1.19.pdf). Есть и публичные бенчмарки разбора относительных дат на локальных моделях ([relative_date_benchmark](https://github.com/Akhrameev/relative_date_benchmark)). Для маленьких локальных моделей это реальная разница.
2. **GTD и цели как цельный метод**: входящие → разбор → контексты → еженедельный обзор → цели по WOOP/OKR/12-недельному году с рефлексией. Близкое найдено только в проприетарных продуктах (Motion, Reclaim, OKR-SaaS вроде [Oboard](https://oboard.io/ai-agents-for-okr-management)) и в мелких наборах вроде [personal-assistant-kit](https://github.com/joegarvey-pm/personal-assistant-kit) (MCP-набор с еженедельными обзорами). Среди крупных open-source агентов этого нет.
3. **Прозрачная память как продуктовое обещание**: источник у каждого факта, «что ты знал на дату X», дифф памяти и учение восстановления из git. Битемпоральная память сама по себе уже есть: плагин relatedb-memory для Hermes, [Graphiti/Zep](https://github.com/getzep/graphiti). Но связки «память пользователя и проекта + git + restore проверяется в CI» не найдено.
4. **Правка офисных файлов на диске, офлайн, с гарантией «не сломать»**: незатронутые части пакета остаются побайтово идентичными, есть превью до/после, поиск указывает лист/ячейку или слайд. У OpenCrabs есть чтение и генерация, но нет правки существующих файлов с такими гарантиями. ChatGPT и Claude правят внутри Microsoft 365, но в облаке и только при наличии M365.

**Паритет** (это нужно иметь, но рекламировать как отличие нельзя): мульти-провайдер, MCP, `SKILL.md`, SIWC (уже есть у OpenClaw, Hermes, T3, OpenCode, Pi), Telegram, cron, единый бинарник на Rust (ZeroClaw, Moltis, OpenCrabs, IronClaw, LocalGPT), демон + клиенты (OpenClaw, bb, T3).

**Где LH заведомо проигрывает:**

- **Каналы и экосистема.** 33 канала у OpenClaw, 20+ у Hermes, 30+ у ZeroClaw. Сотни навыков и тысячи контрибьюторов.
- **Самообучение.** Hermes вкладывает в него с лета 2025, у него есть trajectory export и RL-обучение (Atropos).
- **Кодинг-оркестрация.** T3 Code, bb и сами Claude Code и Codex. Сценарий 2 концепта (OpenSpec → worktree → PR) соло-разработчик не сделает лучше их.
- **Офис внутри приложений.** Claude for M365 и ChatGPT for Excel/PowerPoint работают прямо в Excel и PowerPoint.
- **Проактивность по личным данным.** Gemini Personal Intelligence уже связывает Gmail, Photos и YouTube.
- **Мобильный UX.** Нативные клиенты есть у ChatGPT, Claude, Gemini и T3 Code; у LH в плане только PWA и Telegram.
- **Зрелость и поддержка.** Один разработчик против команд и фондов.

### 1.4 Клинья (wedges): где LH может быть лучшим в нише

| # | Клин | Для кого | Почему лидеры туда не пойдут или не дойдут | Что нужно показать |
|---|---|---|---|---|
| 1 | **«Персональный chief of staff»: GTD + цели + надёжные даты, RU/EN** | Один человек; русскоязычный пользователь с локальной моделью | OpenClaw и Hermes — платформы общего назначения, Motion и Reclaim — облачные календари для команд | ≥ 98% на `temporal-ru-en`, разбор входящих из Telegram, еженедельный обзор |
| 2 | **Память, которой можно доверять и которую можно забрать** | Тот, кто боится привязки к ChatGPT или Claude | У проприетарных продуктов экспорт — это «вставьте промпт и скопируйте» ([Claude help](https://support.claude.com/en/articles/12123587-import-and-export-your-memory-from-claude)) | Импорт из ChatGPT/Claude → факты с источником → git → `lh restore` на чистой машине |
| 3 | **Офисные файлы на диске без M365 и облака** | Аналитики и менеджеры с папками XLSX/PPTX, юристы, госсектор | Лидеры делают надстройки к M365 | Корпус из 30–50 реальных файлов: правка ничего не ломает; поиск с локатором |
| 4 | **Подписки по правилам** | Тот, кто платит за ChatGPT/Kimi и не хочет бана | Большинство агентов либо игнорируют ToS, либо поддерживают одного провайдера | Маршрутизатор: интерактивные запросы — через план, фоновые — через API или локальную модель; честная идентификация клиента |
| 5 | **Память LH как MCP-сервер для других агентов** | Пользователи Claude Code, Codex, Cursor | Mem0 OpenMemory делает похожее, но без GTD/проектов/git | `lh mcp serve memory` → Claude Code помнит решения проекта |

Клин 5 — дешёвый и сильный ход. Он превращает LH из «ещё одного агента, на который надо переехать» в «слой, который усиливает агентов, которыми вы уже пользуетесь».

### 1.5 Что заимствовать и добавить в план

| Что | Откуда | Куда в плане | Зачем |
|---|---|---|---|
| **MCP-сервер памяти** (remember/recall/forget, области «пользователь» и «проект») | [Mem0 OpenMemory](https://mem0.ai/openmemory), набор инструментов [relatedb-memory](https://hermes-agent.nousresearch.com/marketplace/relatedb-memory) | Ф2 (сразу после фактов) | Клин 5; польза даже без UI |
| **Импорт памяти из ChatGPT, Claude и Gemini** | Флоу импорта у Claude и Gemini | Ф2 | Онбординг за 2 минуты, клин 2 |
| **«Memory summary» с кнопкой «исправить»** и «больше не упоминать» | [ChatGPT Memory](https://help.openai.com/en/articles/8590148-memory-in-chatgpt) | Ф2, экран «Память» | Дешёвый и понятный нетехническому пользователю UX |
| **Делегирование кода в Codex app-server тем же SIWC-токеном** вместо своего кодинг-профиля | [SIWC: Codex app-server](https://developers.openai.com/siwc/token-sharing-open-source/codex-app-server) | Ф5, вместо `add-template-code` с собственным исполнителем | Сценарий 2 без конкуренции с Codex |
| **Режим ACP-сервера** (LH как агент в Zed/JetBrains) | Goose, ZeroClaw | Ф5 (Could) | Дистрибуция через редакторы |
| **SOP: процедура по событию с точками подтверждения и возобновлением** | [ZeroClaw SOP](https://github.com/zeroclaw-labs/zeroclaw) | Ф5: еженедельный обзор и рефлексия по цели как SOP | Обзор переживёт перезапуск, шаги проверяемы |
| **Сканирование навыков перед установкой** (сеть, shell, секреты, размер), манифест разрешений | Отчёты Unit 42, Snyk, VirusTotal по ClawHub | Ф5 `add-tool-permissions` | Безопасность как отличие от OpenClaw |
| **Кэш решений для классификаций в «теневом» режиме** (сначала только считаем попадания, кэш включаем по данным) | [OpenCrabs Decision Cache](https://github.com/opencrabs/opencrabs) | Ф3 (разбор входящих) / Ф8 | Экономия токенов на повторах; данные для few-shot |
| **Песочница Apple Container** для shell | [Moltis](https://github.com/moltis-org/moltis) | Ф1 `add-platform-layer` | Нативная для macOS изоляция (н/п по зрелости) |
| **Recipes: переносимые описания сценариев** | [Goose](https://goose-docs.ai/) | Ф4: шаблон проекта = recipe | Шаблоны можно передавать как файлы |
| **Подтверждения с телефона** | [T3 Code](https://github.com/pingdotgg/t3code) | Ф7 | Уже в плане, приоритет подтверждён |
| **Лимит на приложение в SIWC** — показывать «сколько плана съел LH» | [OpenAI help](https://help.openai.com/en/articles/20001542-using-your-chatgpt-plan-in-other-apps-and-sites) | Ф1–Ф2, `lh accounts` | Прозрачность стоимости |

### 1.6 Что убрать из плана или понизить приоритет как неконкурентное

| Пункт плана | Решение | Причина |
|---|---|---|
| WASM-плагины (Ф5 Should) | **Убрать** | Расширяемости через MCP + `SKILL.md` хватает всем лидерам; WASM — месяцы работы без пользовательской ценности |
| Публикация и подпись навыков, маркетплейс шаблонов | **Убрать** | Маркетплейс без сообщества не взлетит, а у ClawHub он стал вектором атак |
| ACP-исполнители кода (Claude Code, Codex CLI, OpenCode) | **Заменить** на делегирование в Codex app-server и ACP-сервер | T3 Code (85 тыс. звёзд) и bb уже это делают |
| Свой кодинг-профиль (сценарий 2 целиком) | **Сузить** до «предложить OpenSpec-изменение и отдать Codex» | Конкуренция с Codex и Claude Code бессмысленна |
| Нативные iOS/Android (Tauri mobile) | **Убрать из 1.0** | PWA + Telegram закрывают захват и подтверждения |
| LoRA на MLX (Ф8 Could) | **Убрать** до появления машины ≥ 16 ГБ | 8 ГБ Mac уже зависал на 4B-модели (см. память проекта); few-shot из исправлений даёт бо́льшую часть эффекта |
| Каналы кроме Telegram | **Не добавлять** | Это игра OpenClaw и ZeroClaw |
| Оптимизация промптов в духе GEPA/DSPy | **Отложить** после 1.0 | Hermes уже делает исследовательскую часть; для витрины хватит eval-регрессии |
| Графики в XLSX/PPTX, Numbers/Keynote | **Убрать** | Low value / high cost |
| Linux desktop (Tauri) | Оставить best effort | Linux-демон и CLI важнее |

---

## Часть 2. Есть ли смысл демонстрировать и распространять в карьерных целях

### 2.1 Рынок 2026: спрос на роли

**AI engineer / applied LLM.**

- Вакансий с «AI engineer» в названии: 104 на 100 тыс. в августе–октябре 2026 против 52,3 годом раньше (+99%). С декабря 2025 их каждый месяц больше, чем вакансий ML engineer. С 1 октября по 22 ноября 2026 такие вакансии публиковали 1 360 компаний ([Incumbently, 24.11.2026](https://www.incumbently.com/research/ai-engineer-jobs)).
- Что просят в описаниях (2 629 вакансий, Incumbently): LLM/GenAI — 79%, Python — 76%, агенты — 72%, RAG — 51%, LangChain/LangGraph — 29%, MCP — 24%, TypeScript/JS — 23%, evals — 21%. По другой выборке ([Mettlespark](https://mettlespark.com/roles/ai-engineer): 3 590 вакансий в США и Канаде, 28.05–24.11.2026): LLM — 69%, Python — 69%, агенты — 66%, observability — 38%, CI/CD — 36%, тестирование — 27%, оценка LLM — 25%. Среди вакансий, где указан стаж, 63% требуют 5+ лет; уровень junior указан в 2% вакансий.
- [Indeed Hiring Lab (08.07.2026)](https://hiringlab.indeed.com/2026/07/08/ai-and-job-postings-from-destruction-to-creation): вакансий в разработке ПО в США стало почти на 15% больше с конца февраля 2025. 71% прироста — senior-роли, 37% — вакансии с AI в названии. При этом их всё ещё на 27,5% меньше, чем до пандемии.
- LinkedIn Jobs on the Rise 2026: AI engineer на первом месте (по пересказу [HR Leader](https://www.hrleader.com.au/business/27698-ai-engineer-tops-linkedin-s-2026-jobs-on-the-rise-list), австралийская выборка; глобальную версию не проверял).

**Rust + AI.** Rust упоминают 2 816 из 102 574 ИТ-вакансий (2,7%, 12-е место среди языков). Из вакансий с указанным уровнем 60% — senior, 26% — staff/principal, 2% — junior. Медиана в Северной Америке — $16,7 тыс./мес (n = 466), 63% — удалёнка ([Jobspective, 01.12.2026](https://jobspective.com/technologies/rust)). Rust в агентной инфраструктуре реально используется: Codex CLI ([openai/codex](https://github.com/openai/codex), Rust, 137 тыс. звёзд), Goose, ZeroClaw, IronClaw, официальный [MCP Rust SDK](https://github.com/modelcontextprotocol/rust-sdk). Но это рантаймы и инфраструктура, а не «прикладной AI engineer».

**Россия.** По Хабр Карьере, медианная зарплата в ИТ за первое полугодие 2026 выросла на 4% при инфляции 4,5–5,5% ([Хабр, 18.09.2026](https://habr.com/ru/companies/habr_career/articles/1083850/)). Вакансии «AI-инженер (LLM, агенты)» на hh.ru есть. Например, у HeadHunter есть вакансия в команду LLM Evals с вилкой до 300 000 ₽ ([hh.ru](https://hh.ru/vacancy/137799855)). Это единичные примеры, а не статистика. Сводных данных по AI/LLM-ролям в РФ за 2026 год из первоисточника я не нашёл (не проверено).

**Вывод.** Спрос растёт, но он про senior-уровень и про Python/TypeScript-стек. Rust — плюс для ролей в агентных рантаймах, инференсе и инфраструктуре, а не входной билет.

### 2.2 Что работодатели ценят в портфолио агентных проектов

Из обзоров найма 2026 года. Это вторичные источники, поэтому привожу их как ориентир:

- **Evals и разбор ошибок важнее красивого UI.** «Один хорошо задокументированный проект с eval-набором, анализом ошибок, трассой, ограничением стоимости и историей деплоя сильнее пяти клонов туториалов» ([JoinAI](https://www.joinai.com/blog/ai-engineer-portfolio-projects)). Там же пересказано, что Anthropic советует кандидатам выносить вперёд независимые исследования, тексты и существенный open-source вклад (первоисточник не проверено).
- **Умение объяснить, почему агент повёл себя так, и поставить эксперимент, который это меняет** ([AgentWay](https://agentway.dev/en/insights/agent-harness-portfolio)). Звёзды GitHub как сигнал прямо обесцениваются ([Aiporate](https://talents.aiporate.com/blog/ai-engineer-portfolio-what-to-look-for)).
- **Надёжность как инженерия**: успешность задач, задержка, стоимость, права доступа, трассируемость, восстановление после сбоев ([Bot Jobs](https://bot-jobs.com/blog/ai-agent-engineer-skills-jobs-portfolio)).
- **Безопасность агентов**: prompt injection, цепочка поставок навыков. Это актуально после инцидентов с ClawHub.
- По частоте в вакансиях (§2.1): observability, CI/CD, тестирование и evals встречаются в 25–38% описаний. Именно это LH может показать лучше среднего пет-проекта.

### 2.3 Ценность Little Helper как витрины

| Компетенция | Чем подтверждается в LH | Насколько редкая |
|---|---|---|
| OAuth 2.0 + PKCE, динамическая регистрация клиента, JWKS-проверка ID-токена, ротация refresh-токенов, Keychain | `add-chatgpt-signin`, мок OAuth-сервер в тестах, live-проверка | Высокая: SIWC для open-source вышел недавно, open-source интеграций в списке OpenAI всего четыре |
| Протоколы LLM: Responses, Messages, Chat Completions, стриминг, tool calling, structured output | `lh-models`: один контракт поверх трёх протоколов | Средняя, но хорошо показывается |
| Тестирование недетерминированных систем: record/replay фикстуры, live-фикстуры | `crates/lh-models/tests/record.rs`, `fixtures/` | Высокая для портфолио, прямо отвечает на «evals/testing» |
| Spec-driven development с агентами (OpenSpec: сценарий → тест) | `openspec/`, правило «каждый Scenario ≥ 1 тест» | Растущая тема (у OpenSpec 76 тыс. звёзд) |
| Системный Rust: tokio/axum-демон, кроссплатформенный слой, CI на macOS и Linux | `lhd`, `lh-platform`, CI | Средняя |
| Локальные модели и честный eval | Спайк дат на qwen3.5:4b, ADR 0003 | Высокая, если опубликовать цифры |
| Архитектурные решения с замерами | ADR 0002 (Relate: 100 тыс. фактов — 4,6 с, 252 МБ, запросы < 1 мс), ADR 0005 | Высокая: «замерил, прежде чем выбрать» |

**Риски:**

1. **Переполненная ниша и вопрос «чем это лучше OpenClaw?».** Это первый комментарий под Show HN [Moltis](https://news.ycombinator.com/item?id=46993587) (131 балл, февраль 2026). На клинья из §1.4 должен отвечать README.
2. **Незавершённость.** Сейчас это провайдеры + CLI. Демо агентного продукта появится не раньше Ф2–Ф3.
3. **Поддержка.** Публичный проект с пользователями требует времени на issues. Это прямо конкурирует с поиском работы.
4. **Юридические риски:**
   - ToS провайдеров (§2.4).
   - Нет LICENSE-файла (сейчас «все права защищены» по умолчанию).
   - Персональные данные: local-first снимает большую часть рисков. Hosted-вариант добавил бы обязанности оператора данных (н/п детали по 152-ФЗ/GDPR).
   - Лицензии зависимостей: Relate — Apache-2.0, LibreOffice вызывается внешним процессом; для MIT/Apache они совместимы.
5. **Восприятие «ИИ написал за тебя».** На HN авторов прямо критикуют за сгенерированные README и посты ([LocalGPT, 331 балл](https://news.ycombinator.com/item?id=46930391)). Тексты нужно писать или хотя бы вычитывать самому.
6. **Время одного разработчика.** План — 43 недели до 1.0. Карьерная ценность появляется раньше, если демонстрировать срезы.
7. **Язык.** Работодатели ищут Python и TypeScript (76% и 23% вакансий). LH на Rust стоит дополнить небольшим Python-артефактом, например eval-харнессом или клиентом MCP-сервера памяти.

### 2.4 Варианты распространения

| Вариант | Плюсы для карьеры | Минусы | Совместимость с SIWC и подписками |
|---|---|---|---|
| **Open-source, MIT OR Apache-2.0** (уже указано в `Cargo.toml`) | Максимум читателей кода; принято в Rust-экосистеме; работодатель может смотреть код без юридических вопросов | Любой может форкнуть в hosted-продукт | ✅ ровно тот случай, для которого написаны доки SIWC «open-source and locally hosted apps» ([OpenAI](https://developers.openai.com/siwc/token-sharing-open-source)) |
| **AGPL-3.0** | Защищает от SaaS-форков; подходит для будущего open-core | Многие компании запрещают AGPL-зависимости. Для витрины это лишний барьер. Смена с MIT на AGPL позже возможна только для нового кода ([разбор AGPL vs MIT](https://www.opensourcestartups.com/blog/agpl-vs-mit)) | ✅ |
| **Dual-license / open-core** (ядро MIT/Apache, платные модули: синхронизация, hosted relay) | Оставляет путь к деньгам | Требует CLA или единоличного авторства; для соло-разработчика это преждевременно | ◐ платная или hosted-часть с SIWC требует [interest form](https://openai.com/form/sign-in-with-chatgpt-interest/) |
| **Закрытый продукт** | Возможна монетизация | Нет витрины кода; нет SIWC без одобрения; конкуренция с бесплатными OpenClaw и Hermes | ✗ без одобрения OpenAI |
| **«Витрина» без поддержки** (open-source, но issues/PR — по возможности) | Минимум времени; код и посты работают на резюме | Меньше пользователей и обратной связи | ✅ |

**Условия провайдеров (на 1 декабря 2026):**

- **OpenAI Sign in with ChatGPT.**
  - Документация по использованию плана написана для «open-source and locally hosted apps». Для «paid or remotely hosted app» нужно заполнить interest form ([OpenAI](https://developers.openai.com/siwc/token-sharing-open-source)).
  - Клиент регистрируется динамически, отдельное одобрение не требуется. Нужны стабильный непрозрачный `ext_agent_host_id`, `store: false` и `stream: true`; часть полей Responses не поддерживается ([preview limitations](https://developers.openai.com/siwc/token-sharing-open-source/preview-limitations)).
  - Запросы расходуют лимиты плана пользователя. Пользователь может ограничить приложение долей недельного лимита ([help](https://help.openai.com/en/articles/20001542-using-your-chatgpt-plan-in-other-apps-and-sites)).
  - Аутентификацию через app-server «никогда не разрешали для коммерческих или hosted сервисов» (цитата из доков OpenAI по пересказу [Dbggr](https://dbggr.dev/articles/claude-chatgpt-subscription-coding-tools)).
  - **Вывод:** SIWC — сильный довод держать LH открытым и локальным. Если когда-нибудь появится hosted-relay или платная версия, сначала нужна interest form.
- **Kimi Code (подписка).** Действуют [community guidelines](https://www.kimi.ai/help/kimi-code/community-guidelines):
  - подписка «только для интерактивного использования»;
  - совместима с «mainstream coding tools and agent frameworks (Kimi CLI, VS Code, Claude Code, OpenCode, OpenClaw, etc.)»;
  - запрещено перепродавать аккаунт, доступ или возможности как сервис;
  - запрещено подделывать или маскировать идентичность клиента;
  - запрещена «non-interactive automation» (скриптовые пакетные запуски, пайплайны разметки);
  - за нарушения сначала ограничивают параллельные запросы.

  **Вывод (интерпретация, не юридическое заключение):** интерактивный чат LH на ключе Kimi Code, судя по тексту, допустим, если LH честно себя называет (свой User-Agent, без маскировки под Kimi CLI). Утренняя сводка, cron, nudges и фоновое извлечение фактов должны идти через ключ [platform.kimi.ai](https://platform.kimi.ai/) с оплатой по факту или через локальную модель. Это нужно заложить в политику маршрутизации.
- **Anthropic.** Сторонним разработчикам запрещено предлагать вход через Claude.ai и направлять запросы через Free/Pro/Max-учётные данные. Разрешено запускать немодифицированный бинарник `claude` под логином пользователя (цитаты из Claude Code legal по [Dbggr](https://dbggr.dev/articles/claude-chatgpt-subscription-coding-tools)). **Вывод:** для LH — только API-ключ. Если делегировать в Claude Code, то через ACP или немодифицированный бинарник.
- **Google.** На 27.11.2026 FAQ Antigravity называл использование стороннего ПО с логином Antigravity нарушением ToS. Сотрудник Google намекнул на «первый шаг» 2 декабря, но без деталей ([enjoy.dev](https://enjoy.dev/blog/gemini-plan-other-apps-december-2/)). **Вывод:** только Gemini API-ключ; следить за новостями после 2 декабря.

**Рекомендация:**

- оставить **MIT OR Apache-2.0** (стандарт Rust, лучший вариант для витрины и для SIWC) и добавить `LICENSE-MIT` и `LICENSE-APACHE`;
- режим — «витрина с ограниченной поддержкой» до конца Ф3;
- к вопросу open-core вернуться, только если появятся внешние пользователи (§2.6).

### 2.5 Как демонстрировать

**Минимум в репозитории (неделя работы, до любых постов):**

- README на английском (и короткий на русском): что это, три клина, GIF на 20 секунд, «что работает сейчас / что в плане», установка одной командой.
- `LICENSE-MIT`, `LICENSE-APACHE`, `SECURITY.md` (куда сообщать об уязвимостях, модель угроз в одном абзаце).
- Раздел «Provider terms»: какие подписки и как используются (§2.4). Это одновременно юридическая гигиена и демонстрация зрелости.
- Бейджи CI (macOS + Linux), число тестов, ссылка на `openspec/specs`.
- Страница «Evals» с цифрами, даже если их пока мало, например точность дат на N примерах для локальной модели.

**Технические посты** (каждый — отдельный артефакт для резюме; порядок соответствует готовности):

1. «Sign in with ChatGPT в Rust: OAuth + PKCE, динамическая регистрация, host ID и подводные камни Responses». Тема новая, конкурентов почти нет.
2. «Как тестировать LLM-провайдеров: record/replay для трёх протоколов».
3. «Модель извлекает, код считает: даты на 4B-модели, eval RU/EN». Цифры до и после.
4. «Битемпоральная память на встраиваемом графе Relate vs SQLite: замеры» (ADR 0002).
5. «Как править XLSX/PPTX и не сломать файл: побайтовые инварианты и корпус реальных файлов».
6. «Соло-разработка с агентами по OpenSpec: каждый сценарий — тест». Что сработало, что нет.

**Площадки:**

- **Хабр** — русскоязычные посты 1, 3, 6.
- **Show HN, r/rust, This Week in Rust** (раздел проектов, н/п по правилам) — англоязычные 1, 2, 4, 5. На Show HN заходят Rust-ассистенты: LocalGPT — 331 балл, Moltis — 131 (февраль 2026). Но к вопросам «чем вы отличаетесь от OpenClaw», «безопасность навыков» и «вы писали это сами?» надо готовиться заранее.
- **Telegram-каналы** про LLM и Rust — анонсы постов Хабра (конкретные каналы не проверял).
- **Доклады.** Rust-митапы, локальные AI-митапы. Для темы «память как MCP-сервер» подходит MCP Dev Summit (AAIF проводит такие мероприятия, например доклад про Goose в Бенгалуру ([AAIF, 07.07.2026](https://aaif.io/blog/how-goose-is-building-a-distributed-ai-teammate-ecosystem/))). Сроки CFP не проверял.

**Вклад в смежные проекты** (часто ценнее собственных звёзд):

- **Relate** (586 звёзд, Rust, молодой, активный): баг-репорты и PR по ограничениям, найденным в спайке (параллельные рёбра в markdown-кодеке, медленный checkpoint — ADR 0002). Высокая заметность при малом объёме.
- **OpenSpec** (76 тыс.): примеры или шаблоны для Rust-проектов, правило «сценарий → тест».
- **MCP Rust SDK** (`rmcp`, 4,2 тыс.): исправления и примеры, которые появятся при реализации MCP-клиента и сервера.
- **agentskills.io**: совместимость импорта навыков.
- **Hermes relatedb-memory**: обмен опытом битемпоральной схемы.

**Метрики успеха** (звёзды — не главное):

| Метрика | Почему важна |
|---|---|
| Дни реального использования автором в неделю (журнал LH) | Доказывает, что продукт живой; это критерий из §8 концепта |
| Опубликованные eval-цифры и их динамика | Ровно то, что ищут в портфолио |
| Число внешних людей, прошедших установку и `restore` | Реальные пользователи |
| Issues и PR не от автора | Сигнал сообщества |
| Принятые PR в Relate / OpenSpec / rmcp | Независимое подтверждение качества кода |
| Приглашения на собеседования и разговоры, где упомянут проект | Конечная карьерная цель |
| Прочтения и обсуждение постов | Охват |

### 2.6 Рекомендация: план на 3–6 месяцев

Сроки ниже — грубая оценка по длительностям этапов из §8 концепта (Ф1 — 6 недель, Ф2 — 4, Ф3 — 5) от сегодняшней даты; их нужно пересчитать по фактической скорости после Ф1.

| Когда | Что показать | Артефакты |
|---|---|---|
| **Сейчас (декабрь 2026)** | Гигиена репозитория | LICENSE-файлы, README, `SECURITY.md`, «Provider terms»; пост 1 (SIWC в Rust) — он готов уже сейчас |
| **После Ф1 (≈ середина января 2027)** | **Демо-срез v0.1**: `lhd` под launchd/systemd, `lh chat` с тредами, SIWC + OpenRouter + Ollama, офлайн-сценарий 5, record/replay-тесты, headless на Linux | Видео на 2–3 минуты; пост 2 (record/replay); Show HN **не делать**, пока нет памяти |
| **После Ф2 (≈ середина февраля)** | Память: «запомни/забудь» с источником, git-бэкап, `lh restore` на чистой машине в CI, **MCP-сервер памяти** для Claude Code/Codex, импорт из ChatGPT/Claude | Пост 4 (Relate vs SQLite); **первый Show HN** с клиньями 2 и 5 — это первый момент, когда на «чем лучше OpenClaw» есть ответ |
| **После Ф3 (≈ конец марта)** | **Первая версия для ежедневного использования**: движок дат ≥ 98% на `temporal-ru-en`, GTD-захват из Telegram, разбор входящих, «Сегодня» | Пост 3 (даты) на Хабре; видео «неделя с LH»; **точка решения** (ниже) |
| **Ф4–Ф5 (апрель — июнь)** | Проекты/шаблоны (recipes), навыки + сканер, цели с еженедельным обзором как SOP, делегирование кода в Codex app-server | Пост 6 (OpenSpec соло); доклад на митапе |
| **Ф6 (за горизонтом 6 месяцев)** | Офис | **Тонкий срез «поиск с локаторами» (XLSX/PDF, только чтение) перенести в Ф4**, правку оставить в Ф6; пост 5 после корпусных тестов |

**Минимальный демонстрационный срез** (что должно работать для первого публичного показа, ≈ конец Ф2):

1. Установка одной командой (Homebrew tap или `cargo binstall`), `lh doctor` зелёный.
2. `lh login chatgpt` → чат на плане ChatGPT; `lh ask --local` → тот же чат на Ollama.
3. «Запомни, что…» → факт с источником → `lh memory why <факт>` → git-коммит.
4. Новый каталог → `lh restore <repo>` → память на месте.
5. Claude Code через MCP-сервер LH отвечает с учётом фактов проекта.
6. Страница Evals: даты (даже черновые), процент прошедших тестов, CI на двух ОС.

**Критерии: продолжать публично или нет** (моё предложение; проверять в точке решения после Ф3 и затем раз в квартал):

Продолжать публично, если выполнены **хотя бы два** условия:

- автор пользуется LH ≥ 4 дней в неделю две недели подряд;
- ≥ 5 внешних людей установили LH или открыли issue/PR;
- хотя бы один пост собрал заметное обсуждение (Хабр — в топе хаба, HN — на главной) **или** принят PR в Relate/OpenSpec/rmcp;
- проект упоминали на собеседованиях или он привёл к разговору с работодателем.

Перевести в режим «витрина без поддержки» (код открыт, развитие для себя, без обещаний), если:

- после Ф3 и двух постов нет внешних пользователей и обсуждения;
- или LH отнимает > 10–12 часов в неделю в период активного поиска работы;
- или лидер закрывает клин: например, Hermes или OpenClaw выпускают полноценный GTD с целями и надёжными датами. Тогда разумнее перенести вклад в их экосистему (плагин памяти или GTD-навык), чем конкурировать.

Остановить публичное развитие и закрыть интеграции подписок, если провайдер явно запретит такой сценарий (например, OpenAI изменит условия SIWC для open-source или Kimi сочтёт LH нарушением). Тогда оставить только API-ключи и локальные модели.

---

## Источники

Проверены 1 декабря 2026 (GitHub — через REST API 1 декабря 2026, ~09:40 UTC).

**Провайдеры и условия**
- OpenAI SIWC: https://developers.openai.com/siwc ; https://developers.openai.com/siwc/token-sharing-open-source ; https://developers.openai.com/siwc/token-sharing-open-source/preview-limitations ; https://developers.openai.com/siwc/token-sharing-open-source/codex-app-server ; https://developers.openai.com/siwc/llms-full.txt ; interest form: https://openai.com/form/sign-in-with-chatgpt-interest/
- OpenAI help: https://help.openai.com/en/articles/20001542-using-your-chatgpt-plan-in-other-apps-and-sites ; https://help.openai.com/en/articles/20001410-sign-in-with-chatgpt ; партнёры: https://learn.chatgpt.com/docs/sign-in-with-chatgpt
- Kimi Code: https://www.kimi.ai/help/kimi-code/community-guidelines ; https://www.kimi.com/en/help/kimi-code/membership-guide ; https://www.kimi.ai/help/kimi-code/benefits ; https://www.kimi.com/code/docs/en
- Anthropic: https://support.claude.com/en/articles/15036540-use-the-claude-agent-sdk-with-your-claude-plan ; https://docs.anthropic.com/en/docs/claude-code/legal-and-compliance
- Сводный разбор подписок (вторичный): https://dbggr.dev/articles/claude-chatgpt-subscription-coding-tools (14.10.2026, обновлён 19.11.2026)
- Google/Gemini: https://enjoy.dev/blog/gemini-plan-other-apps-december-2/ (27.11.2026); https://replicas.dev/resources/gemini-cli-api-key

**Проприетарные продукты**
- ChatGPT: https://help.openai.com/en/articles/8590148-memory-in-chatgpt ; https://openai.com/academy/projects/ ; https://learn.chatgpt.com/docs/projects ; https://help.openai.com/en/articles/7260999-exporting-your-chatgpt-history-and-data ; https://help.openai.com/en/articles/20001063-chatgpt-for-excel-and-google-sheets ; https://help.openai.com/en/articles/20001242-chatgpt-for-powerpoint ; https://openai.com/index/chatgpt-for-your-most-ambitious-work
- Claude: https://support.claude.com/en/articles/12123587-import-and-export-your-memory-from-claude ; https://support.claude.com/en/articles/9519177-how-can-i-create-and-manage-projects ; https://support.claude.com/en/articles/13854387 ; https://support.claude.com/en/articles/15520349-use-claude-cowork-on-web-desktop-and-mobile ; https://claude.com/claude-for-microsoft-365
- Gemini: https://gemini.google/overview/personal-intelligence ; https://gemini.google/us/release-notes/ ; https://www.engadget.com/2315475/google-gemini-memory-summary-see-what-remembers-about-you/ ; https://blog.google/innovation-and-ai/products/gemini-app/switch-to-gemini-app
- Notion: https://www.notion.com/help/custom-agents ; Motion: https://www.usemotion.com/ , https://theaiagentindex.com/agents/motion ; Reclaim: https://dropbox.tech/machine-learning/evolving-calendar-assistant-reclaim-to-be-ai-native

**Open-source агенты и инструменты**
- OpenClaw: https://github.com/openclaw/openclaw ; https://docs.openclaw.ai/concepts/memory ; https://oneclickclaw.io/news/openclaw-turns-one
- Безопасность навыков: https://unit42.paloaltonetworks.com/openclaw-ai-supply-chain-risk ; https://labs.cloudsecurityalliance.org/research/csa-research-note-openclaw-clawhub-supply-chain-risk-2026070 ; https://blog.virustotal.com/2026/10/from-automation-to-infection-part-iii.html ; https://research.snyk.io/blog/skill-analysis/
- Hermes Agent: https://hermes-agent.nousresearch.com/docs ; https://hermes-agent.nousresearch.com/docs/user-guide/features/skills ; https://hermes-agent.nousresearch.com/marketplace/relatedb-memory
- bb: https://github.com/get-bb/bb ; https://getbb.app/ · T3 Code: https://github.com/pingdotgg/t3code
- Goose: https://goose-docs.ai/ ; https://goose-docs.ai/blog/2026/04/07/goose-moves-to-aaif/ ; AAIF: https://aaif.io/about ; https://aaif.io/blog/how-goose-is-building-a-distributed-ai-teammate-ecosystem/
- Rust-агенты: https://github.com/zeroclaw-labs/zeroclaw ; https://github.com/nearai/ironclaw ; https://near.ai/blog/introducing-ironclaw-1-0 ; https://github.com/moltis-org/moltis ; https://pen.so/2026/02/12/moltis-a-personal-ai-assistant-built-in-rust ; https://github.com/opencrabs/opencrabs ; https://github.com/localgpt-app/localgpt
- Show HN: https://news.ycombinator.com/item?id=46993587 (Moltis) ; https://news.ycombinator.com/item?id=46930391 (LocalGPT)
- Оболочки: https://docs.openwebui.com/features/chat-conversations/memory ; https://docs.openwebui.com/features/extensibility/plugin/tools ; https://openwebui.com/license/ ; https://github.com/LibreChat-AI/LibreChat ; https://www.jan.ai/docs/agent ; https://lmstudio.ai/docs/integrations/mcp-remote ; https://lmstudio.ai/blog/mcp ; https://docs.msty.ai/studio/knowledge-stacks/overview ; https://github.com/khoj-ai/khoj ; https://github.com/khoj-ai/pipali
- Память: https://mem0.ai/openmemory ; https://docs.mem0.ai/platform/features/graph-memory ; https://github.com/letta-ai/letta-code ; https://github.com/getzep/graphiti
- Прочее: https://github.com/joegarvey-pm/personal-assistant-kit ; https://oboard.io/ai-agents-for-okr-management ; https://github.com/Akhrameev/relative_date_benchmark ; https://aclanthology.org/2026.findings-emnlp.2149.pdf ; https://aclanthology.org/2026.iwsds-1.19.pdf ; https://github.com/modelcontextprotocol/rust-sdk ; https://github.com/agentskills/agentskills ; https://github.com/Fission-AI/OpenSpec ; https://github.com/relatedb/relate

**Рынок труда и карьера**
- https://www.incumbently.com/research/ai-engineer-jobs (24.11.2026)
- https://mettlespark.com/roles/ai-engineer (выборка 28.05–24.11.2026)
- https://hiringlab.indeed.com/2026/07/08/ai-and-job-postings-from-destruction-to-creation
- https://www.hrleader.com.au/business/27698-ai-engineer-tops-linkedin-s-2026-jobs-on-the-rise-list
- https://jobspective.com/technologies/rust (01.12.2026)
- https://habr.com/ru/companies/habr_career/articles/1083850/ (18.09.2026); https://hh.ru/vacancy/137799855
- Портфолио (вторичные): https://www.joinai.com/blog/ai-engineer-portfolio-projects ; https://agentway.dev/en/insights/agent-harness-portfolio ; https://talents.aiporate.com/blog/ai-engineer-portfolio-what-to-look-for ; https://bot-jobs.com/blog/ai-agent-engineer-skills-jobs-portfolio
- Лицензии: https://www.opensourcestartups.com/blog/agpl-vs-mit ; https://www.linuxfoundation.org/hubfs/Research%20Reports/LFResearch_COSSReport_102926.pdf

**Не проверено / не найдено:** число мессенджер-интеграций у ChatGPT/Claude/Gemini; лицензия Jan; функции памяти у Goose; GTD/календарь в Gemini; глобальная (не австралийская) версия LinkedIn Jobs on the Rise 2026; цитата Anthropic о найме (только пересказ JoinAI); сводная статистика по AI/LLM-вакансиям в РФ; правила раздела проектов в This Week in Rust; конкретные Telegram-каналы и сроки CFP.
