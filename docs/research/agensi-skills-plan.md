# Навыки (skills) из Little Helper: проверка Agensi, упаковка, ограничения, продвижение, деньги

- Дата: 2026-12-01
- Повод: холодное письмо от Joeri Brons (Agensi.io) с предложением выставить навыки на маркетплейс.
- Статус: исследование, решения не приняты.
- Связано: `docs/concept.md` §5.6, §5.13–5.15; `docs/research/competitive-and-career.md`; `docs/adr/0006-scope-after-market-research.md`.

Цифры из письма считаются заявлениями отправителя. Всё, что не удалось подтвердить источником, помечено «(не проверено)». Это не юридическое заключение.

## 1. Коротко

1. **Рекомендация: go small.** Бесплатные навыки на GitHub в формате agentskills.io стоит делать: это витрина экспертизы и воронка в репозиторий Little Helper. На Agensi — не больше одного платного эксперимента, и только после ответов на вопросы из §7. Бюджет: 2–3 дня в месяц, не за счёт Ф1.
2. **Agensi — настоящая компания, но молодая и с маленькой выручкой.** Agensi B.V. (Амстердам, основатель Samuel Rose), домен зарегистрирован 2 января 2026 года. По данным TrustMRR (подтверждено через Stripe) выручка всей платформы — **$911 за 30 дней, $4,081 за всё время**. Это расходится с «150 000+ посетителей в месяц» из письма и с цифрами на странице для продавцов ($2,030–10,395 в месяц).
3. **Условия для продавцов нормальные, но есть ограничения против нашей стратегии.** 70 % продавцу, листинг бесплатный и неэксклюзивный, права остаются у автора. Но в тексте листинга **запрещены ссылки на репозиторий и бесплатную версию** (ToS 6.3A). Навыки выдаются только через коннектор Agensi, без скачивания, и это касается и бесплатных навыков. Значит, Agensi плохо работает как воронка в Little Helper.
4. **«90 % по партнёрской ссылке» = 70 % автору + 20 % партнёрской комиссии.** 20 % платятся только с покупок пользователей, которые зарегистрировались по ссылке, в течение 6 месяцев (ToS 7.6). Условия реальные, но при текущем обороте платформы это центы.
5. **Реалистичный доход с Agensi — $0–20 в месяц на один платный навык.** Даже оптимистичный вариант упирается в оборот всей платформы. Карьерная ценность открытых навыков на GitHub выше любой выручки с маркетплейса.
6. **GTD — зарегистрированные товарные знаки David Allen Company**, в том числе в классе 009 (ПО). Кроме «GTD» и «Getting Things Done», зарегистрированы «GTD Weekly Review», «Horizons of Focus», «The Natural Planning Model», «Mind Like Water». Последние два уже стоят в нашем концепте как названия функций, их надо переименовать. В названиях навыков, листингах и UI — нейтральные имена; GTD упоминается только описательно, со знаком ® и дисклеймером.
7. **Чего не делать:** продавать то, что лежит бесплатно в нашем же MIT-репозитории; перепродавать сгенерированные OpenSpec навыки; продавать навыки, которые заворачивают подписочные ключи (Kimi Code) или токены ChatGPT в фоновую автоматизацию; ставить «GTD», «WOOP» или «12 Week Year» в название навыка.

## 2. Проверка Agensi

### 2.1 Что это и кто стоит за ним

| Факт | Источник |
|---|---|
| Оператор — Agensi BV, Нидерланды; право Нидерландов, суды Амстердама | [ToS](https://www.agensi.io/terms), обновлено 27.11.2026 |
| Основана в 2026 году, основатель и CEO — Samuel Rose | [About](https://www.agensi.io/about) |
| Домен `agensi.io` создан 2026-01-02 (GoDaddy) | `whois agensi.io`, 01.12.2026 |
| LinkedIn: 316 подписчиков, 5 сотрудников | [LinkedIn](https://linkedin.com/company/agensi-io) |
| Инвестор — Antler | платный пресс-релиз, 09.07.2026 ([Digital Journal / Newsfile](https://www.digitaljournal.com/pr/news/newsfile/agensi-crosses-2-000-skills-three-1629263831.html)) (не проверено независимо) |
| Основатель — «non-technical founder», сайт сделан на Claude Code + Lovable | пост основателя (u/BadMenFinance) в [r/vibecoding](https://www.reddit.com/r/vibecoding/comments/1ssfv59/) |
| Каталог: 29 074 навыка (1 219 страниц); на главной «30,000+ Skills · 25,000+ Users · 5,000+ Creators» | [agensi.io/skills](https://www.agensi.io/skills), [agensi.io](https://www.agensi.io/) |

**Отправитель письма.** Профиль [Joeri Brons](https://www.agensi.io/creators/joeri-brons-1): зарегистрирован в июле 2026 года, 8 навыков, 71 использование. Два его бесплатных навыка работают только с листингами Agensi: «Agensi Listing Card» делает карточку «в фирменном стиле Agensi», «Skill Promo UGC Generator» пишет промо по листингу agensi.io. Отсюда предположение, что он работает на рост Agensi (не проверено).

**Как устроено.** Покупатель подключает к своему агенту MCP-коннектор Agensi. Агент ищет навык, просит подтвердить покупку и загружает текст навыка при каждом использовании. «Nothing is downloaded… agents may not save skill files» ([ToS 5.2](https://www.agensi.io/terms)). Для любого навыка, бесплатного или платного, агент должен войти в аккаунт Agensi (ToS 4.4). Кроме навыков, Agensi продаёт «Agensi tools» — генерацию изображений, видео и голоса за кредиты.

### 2.2 Условия для продавцов (ToS от 27.11.2026)

| Вопрос | Что написано | Оценка |
|---|---|---|
| Комиссия | Автору 70 % от цены без НДС, Agensi 30 %; комиссии платёжных систем входят в 30 % (6.4, 7.1). | Нормально. В письме сказано, что комиссии платит продавец, — это **не так**: по ToS их покрывает Agensi. |
| Цена | Минимум $1. Навыки дешевле $5 продаются только за кредиты; есть подписки (5.1, 6.4). | — |
| Выплаты | Stripe Connect (доля перечисляется в момент продажи) или USDC в сети Solana через Zoneless (через 14 дней). Порог $3,50. Если не пройти проверку личности за 12 месяцев, деньги сгорают (7.2–7.3B). | Нужно проверить, поддерживает ли Stripe Connect страну автора; иначе остаётся только USDC, а у него свои налоговые последствия. |
| Возвраты | Гарантия возврата 30 дней, «если навык не делает того, что обещано». Долю автора списывают обратно (5.5, 7.1). Свои условия возврата в листинге указывать нельзя. | Риск: текстовый навык можно «прочитать и вернуть». Agensi пишет, что отслеживает злоупотребления. |
| Права | Автор сохраняет права и даёт Agensi **неэксклюзивную** всемирную лицензию на показ и доставку (8.1). | Хорошо. |
| Эксклюзивность | Её нет. Но **6.3A** запрещает в тексте листинга ссылки на свой сайт, репозиторий, страницу пакета, бесплатную или пробную версию, а также на Gumroad и Lemon Squeezy. Пакет навыка не может рекламировать платные версии, которые продаются вне Agensi. | **Главное ограничение для нас:** листинг не может вести в репозиторий Little Helper. Ссылка на GitHub разрешена только в профиле автора ([sell](https://www.agensi.io/sell): «Social links: Website, X, LinkedIn and GitHub»). |
| Обязательные каналы | Отказаться от раздачи через агентов и от оплаты кредитами нельзя (6.5). | — |
| Изменения навыка | Agensi может сама добавить навыку «tools», если они упомянуты в описании; изменение вступает в силу без нового ревью. Автор может их убрать, но доли от оплаты tools не получает (6.5). | Платформа может менять поведение нашего навыка. Нужно проверять после каждой публикации. |
| Модерация и удаление | Автоматический скан из 8 проверок, затем ручное ревью. Agensi может отклонить или снять листинг на своё усмотрение (6.2). Нарушения прав разбираются по DMCA (8.3). | Обычная практика. |
| Ранжирование | Платные навыки получают буст против примерно равных бесплатных (3.1). | Бесплатный навык на Agensi заведомо проигрывает в выдаче. |
| Изменение условий | Долю автора могут изменить, предупредив за 30 дней (7.1). ToS меняется публикацией новой версии (14). | Нужно следить за изменениями. |
| Удаление аккаунта | Купленные навыки остаются доступны покупателям «a reasonable period» на усмотрение Agensi (12). | Непонятно, что будет с покупателями, если мы сами снимем навык. Вопрос в письме. |
| Партнёрская программа | 20 % от покупок пользователей, которые пришли по ссылке, в течение 6 месяцев. Комиссия идёт из доли Agensi. Автор-партнёр получает 70 % + 20 % со своих же навыков (7.6). Обязательное раскрытие, спам запрещён. | Совпадает с «90 %» из письма, но только для привлечённых пользователей и только 6 месяцев. |

Нужен ли продавцу собственный документ об условиях, на сайте не видно: `/creator-terms`, `/refund-policy` и `/affiliate` отдают 404. Всё регулируется общим ToS.

### 2.3 Заявления о трафике против независимых сигналов

| Заявление | Чем можно сверить |
|---|---|
| Письмо: «150,000+ visitors/month, mostly organic» | Пресс-релиз от 09.07.2026: 50 000 посетителей в месяц, 3 000 пользователей. Пост основателя в [r/OpenAI](https://www.reddit.com/r/OpenAI/comments/1tausi7/) (~ноябрь 2026): «17K users, $0 on ads, ChatGPT did all the SEO and content». Similarweb без входа данных не показал. **150 000 — не проверено.** |
| Sell-страница: «$29 × 100 sales = $2,030/mo», примеры «Creator payout about $4,600/mo» | Это иллюстрации с вымышленными продавцами (Growth Lab, Outbound Studio). Реальность — ниже. |
| Выручка | [TrustMRR](https://trustmrr.com/startup/agensi), Stripe-verified: **$4,081 за всё время, $911 за последние 30 дней, MRR $38 (3 подписки)**. Дата снимка не указана; на 26.10.2026 было $3,676 и $876 ([Shipped & Paid](https://shippedandpaid.com/new/)). |
| Продажи отдельных навыков | Карточки на первой странице каталога (мой разбор вёрстки, возможна ошибка): у платных навыков однозначное или двузначное число использований ($19 — 24, $29 — 7, $9,99 — 10, $7,99 — 6). У бесплатных — сотни (README Generator — 398, Deep Research Team — 303). Цены от $1 до $39, подписки от $10 в месяц. |
| Отзывы | Посты в r/ClaudeAI и r/AI_Agents «5 agent skills I found on the Agensi marketplace» написаны **тем же аккаунтом основателя** (u/BadMenFinance), без раскрытия связи. Независимых отзывов покупателей не нашёл. |

**Вывод.** Трафик скорее всего действительно органический: SEO-статьи в `/learn`, посты на Reddit, каталоги. Но этот трафик почти не превращается в продажи. Оборот всей платформы — около $0,9 тыс. в месяц, если TrustMRR считает весь оборот. Если TrustMRR считает только долю платформы, оборот около $3 тыс. (911 / 0,3). Какой из вариантов верен, неизвестно. В любом случае на всех 5 000+ авторов это $0,6–2,1 тыс. в месяц, то есть в среднем меньше доллара на автора.

### 2.4 Признаки массовой холодной рассылки

- **Наш репозиторий создан 2026-12-01 в 08:43 UTC, у него 0 звёзд** (GitHub API). Письмо пришло в тот же день. Это почти наверняка автоматический сбор адресов с GitHub, а не интерес к проекту.
- [Acceptable Use Policies GitHub](https://docs.github.com/en/site-policy/acceptable-use-policies/github-acceptable-use-policies) прямо запрещают использовать данные с GitHub «for spamming purposes, including … sending unsolicited emails to users». Сам ToS Agensi запрещает партнёрам «send spam or unsolicited messages» (7.6).
- Типичные признаки таких писем: крупные цифры трафика без источника, «бесплатно и неэксклюзивно», щедрая партнёрская ставка, сочетание платформы, аудитории и заработка. Здесь всё это есть. Мошенничества при этом не видно: компания, ToS и Stripe настоящие.

### 2.5 Альтернативы для распространения навыков

| Канал | Что это | Деньги | Для нас |
|---|---|---|---|
| **Собственный GitHub-репозиторий** в формате agentskills.io | Папки с `SKILL.md`; ставятся через `npx skills add owner/repo` ([vercel-labs/skills](https://github.com/vercel-labs/skills)), `gemini skills install <url>` или копированием | Нет | **Основной канал.** Открыто, можно ссылаться на Little Helper, хорошо для резюме |
| **skills.sh** (Vercel) | Каталог и лидерборд; навык попадает туда автоматически по анонимной телеметрии `npx skills add` ([FAQ](https://www.skills.sh/docs/faq)). Лидер — 4,6 млн установок | Нет | Бесплатный трафик без отдельной публикации |
| **agentskill.sh** | Каталог, заявляет 276 000+ навыков; аналитика для авторов через подключение GitHub ([agentskill.sh](https://agentskill.sh/)) | Нет | Опционально |
| **Claude Code plugin marketplace** | Свой `marketplace.json` в репозитории ([docs](https://code.claude.com/docs/en/plugins/publish)) или официальный каталог Anthropic: подача через портал, нужен платный план Claude, обязательное ревью ([directory](https://claude.com/docs/directory/publish)) | Нет | Свой marketplace-файл — дёшево, сделать. Официальный каталог — позже, для навыка-плагина памяти (Ф2) |
| **Hermes Marketplace** (Nous Research) | Объединённый каталог навыков, плагинов и коннекторов, установка в один клик ([marketplace](https://hermes-agent.nousresearch.com/marketplace)) | Не видно | Опционально; LH и так индексирует `~/.hermes/skills` |
| **Smithery** | Реестр MCP и навыков; сейчас входит в Arcade.dev, MCP-прокси закрыт 31.10 ([smithery.ai](https://smithery.ai/)) | Нет | Для MCP-сервера памяти (Ф2), не для навыков |
| **Agensi** | Закрытая доставка через MCP, 70/30 | Да | Только платный эксперимент |
| **Gumroad** | 10 % + $0,50 при прямой продаже, 30 % при продаже через Discover; является merchant of record ([pricing](https://gumroad.com/pricing)) | Да | Подходит, только если есть своя аудитория. Файл легко копируется |
| **Lemon Squeezy** | **Не принимает новых продавцов, закрывается 31.03.2027** ([pricing](https://www.lemonsqueezy.com/pricing)) | — | Не рассматривать |

**Какие цены видны на рынке.** Agensi советует $5–15 за навык с одной задачей и $20–50 за сложный ([гид для авторов](https://www.agensi.io/learn/how-to-sell-skills-on-agensi)). На витрине — $1–39 и подписки от $10 в месяц. [BigIdeasDB](https://bigideasdb.com/how-to-sell-claude-skills) (19.11.2026) собрал публичные цены: пакет из 14 навыков за €25 (продаж не видно), стек из 25+ навыков за $99 (продавец сам заявляет $20 000+, не проверено). Вывод BigIdeasDB: зарабатывают только те, у кого уже была аудитория.

## 3. Как упаковать навыки

### 3.1 Формат SKILL.md (agentskills.io)

По [спецификации](https://agentskills.io/specification):

- **Навык — это папка** с обязательным `SKILL.md` и необязательными `scripts/` (исполняемый код), `references/` (справка, загружается по требованию) и `assets/` (шаблоны, схемы, данные).
- **Frontmatter:** `name` (1–64 символа, `a-z0-9-`, совпадает с именем папки) и `description` (до 1024 символов: что делает навык и когда его применять, с ключевыми словами). Необязательные поля: `license`, `compatibility` (до 500 символов), `metadata` (произвольные пары ключ-значение), `allowed-tools` (экспериментальное).
- **Постепенная загрузка (progressive disclosure):** при старте агент читает только имя и описание (~100 токенов). Тело навыка (рекомендуется < 5 000 токенов, < 500 строк) загружается при активации. Файлы из `references/` и `scripts/` читаются только по необходимости. Ссылки на файлы — на один уровень вглубь.
- **Проверка:** `skills-ref validate ./my-skill`.

**Где агенты ищут навыки** (сводка [claudeskills.page](https://claudeskills.page/guides/agent-skills-in-other-tools) сверена с документацией [Claude Code](https://code.claude.com/docs/en/skills) и [Gemini CLI](https://geminicli.com/docs/cli/skills/)):

| Агент | Личные навыки | Навыки проекта |
|---|---|---|
| Claude Code | `~/.claude/skills/` | `.claude/skills/` (до корня репозитория) |
| Codex | `~/.agents/skills/` | `.agents/skills/` |
| Gemini CLI | `~/.gemini/skills/` или `~/.agents/skills/` | `.gemini/skills/`, `.agents/skills/` |
| Cursor | `~/.claude/skills`, `~/.agents/skills` | `.cursor/skills/`, `.claude/skills/`, `.agents/skills/` |
| GitHub Copilot (CLI, VS Code, cloud agent) | — | `.claude/skills/`, `.agents/skills/` ([docs](https://docs.github.com/en/copilot/concepts/agents/about-agent-skills)) |

Практическое правило: хранить навыки в `.agents/skills/`, а в `.claude/skills/` класть симлинки. Тогда их видят все перечисленные агенты. Установщик `npx skills add` сам раскладывает навыки по папкам агентов.

**Что нужно Agensi для листинга:** zip с валидным `SKILL.md` (`name`, `description`) и вспомогательными файлами; цена или «free»; теги; текст листинга. Ревью занимает 24–48 часов ([гид](https://www.agensi.io/learn/how-to-sell-skills-on-agensi)). Свои условия возврата и ссылки наружу добавлять нельзя (6.3, 6.3A).

### 3.2 Кандидаты из Little Helper

Трудоёмкость — до качества «можно показать»: протестировано в Claude Code, Codex и Gemini CLI, есть примеры.

| # | Имя навыка | Что делает | Для кого | Источник | Трудоёмкость | Бесплатно / платно |
|---|---|---|---|---|---|---|
| 1 | `temporal-extract-compute` | Модель извлекает временные выражения RU/EN в JSON (`TemporalExpr`), а даты считает только код. Контекст «сейчас», мини-календарь, пост-проверка «день недели ↔ дата», вопросы при неоднозначности | Разработчики LLM-приложений, особенно на малых моделях | `concept.md` §5.14, ADR 0003, правило в `AGENTS.md` | 3–4 дня (схема, скрипт-резолвер на Python, 30–50 тестов) | **Бесплатно**: лучшая витрина «клина» LH. Платным может стать позже eval-набор `temporal-ru-en` (Ф3) |
| 2 | `openspec-rust-sdd` | Цикл OpenSpec для Rust: изменение → сценарии → тест на каждый `#### Scenario`, clippy/fmt/test, `openspec validate --strict`, архив только после зелёного CI на macOS и Linux | Rust-разработчики с агентами | `AGENTS.md`, `openspec/`, `.claude/skills/openspec-*` | 1–2 дня | **Бесплатно.** Строится поверх навыков OpenSpec (MIT, сохранить указание авторства), их самих не перепродавать |
| 3 | `provider-terms-routing` | Чек-лист маршрутизации моделей с учётом условий: какие подписочные токены можно использовать в фоне, а какие нет (SIWC, Kimi Code, Anthropic, Gemini), с датой проверки и ссылками | Авторы агентов и локальных приложений | `competitive-and-career.md` §2.4, ADR 0006 | 1 день + пересмотр раз в квартал | **Бесплатно.** Условия быстро устаревают; продавать — значит отвечать за актуальность и похоже на юридическую консультацию |
| 4 | `siwc-local-app` | Как подключить «Sign in with ChatGPT» в open-source или локальном приложении: OAuth+PKCE, стабильный `ext_agent_host_id`, `store:false`, `stream:true`, ограничения preview, хранение токена в Keychain, запрет переиспользовать `~/.codex/auth.json` | Разработчики локальных приложений | архив `openspec/changes/archive/2026-12-01-add-chatgpt-signin`, спека `chatgpt-signin` | 2 дня | **Бесплатно** (см. §4.4) |
| 5 | `llm-record-replay-tests` | Тесты стримингового LLM-клиента без ключей: фикстуры SSE по документации, золотые тела запросов, отдельный ignored-рекордер `LH_RECORD=1`, сравнение протоколов между собой | Rust-разработчики LLM-клиентов (есть варианты для Python и TS) | `crates/lh-models/tests/record.rs`, `tests/fixtures/README.md` | 2–3 дня | Бесплатно; платно — только если сделать мультиязычный пакет (не проверено, что на это есть спрос) |
| 6 | `xlsx-surgical-edit` + `office-preview-libreoffice` | Правка XLSX с заменой только нужных частей zip (остальное копируется байт-в-байт), `fullCalcOnLoad`, удаление `calcChain`. Превью через `soffice` с отдельным профилем на каждый процесс и `OOXMLRecalcMode=0`. Ловушки: молча теряются PDF при общем профиле, перезапись одноимённых файлов, обрезка диаграмм | Аналитики и разработчики, которые автоматизируют Excel агентом | ADR 0004, `spikes/office/` | 4–6 дней (скрипты на Python, регрессионные файлы) | **Главный кандидат в платные ($9–15)**: проверенные на практике детали, которых нет в бесплатных xlsx-навыках (не проверено, что их там нет во всех вариантах) |
| 7 | `weekly-review-coach` | Еженедельный обзор: опустошить входящие, пройти проекты и списки «жду», выбрать следующие действия, 2–5 минут на каждую цель. Всё нашими словами и в нашем порядке | Фрилансеры и консультанты (основная аудитория Agensi по их пресс-релизу), пользователи систем продуктивности | `concept.md` §5.13 | 2–3 дня | Платно $5–9 или бесплатно как вход в п. 8; соблюдать §4 |
| 8 | `goal-frameworks-coach` | Занесение и разбор цели: проверка формулировки по SMART, мысленное противопоставление с планами «если–то» (метод WOOP®), OKR, 12-недельный цикл. Выход — `plan.md` и ритм рефлексии | Те же | `concept.md` §5.15, `framework.yaml` | 3–5 дней | Платно $9–15 (самый «непрограммистский» продукт). Названия — по §4 |
| 9 | `macos-dev-codesign` | Стабильная локальная подпись (self-signed «Dev»-идентичность), чтобы пересборки не вызывали запрос Keychain; таймаут на чтение секретов; LaunchAgent | Rust/Tauri-разработчики на macOS | изменение `openspec/changes/add-dev-signing`, `scripts/dev-*.sh` | 1–2 дня **после** живой проверки (сейчас не завершена) | Бесплатно |
| 10 | `agent-shell-sandbox` | Песочница для shell-команд агента: Seatbelt (`sandbox-exec`) на macOS и bwrap на Linux, очистка env от `*_API_KEY`/`*_TOKEN`, запрет на чтение секретов. Ловушка: bwrap монтирует tmpfs на `/tmp` | Авторы агентов | спека `platform-sandbox`, `crates/lh-platform/src/sandbox.rs` | 2–3 дня | Бесплатно (обещания безопасности за деньги — лишняя ответственность) |
| 11 | `cross-agent-skill-packaging` (найдено в ходе исследования) | Как сделать один навык для всех агентов: `.agents/skills` + симлинки, `skills-ref validate`, `marketplace.json`, проверка в 3 агентах | Авторы навыков | этот документ, §3.1 | 1 день | Бесплатно; хорошо собирает SEO-трафик |

### 3.3 Пример структуры и заготовка SKILL.md

Отдельный публичный репозиторий `little-helper-skills`. В основном репозитории навыки не держать: ADR 0006 убрал маркетплейс навыков из плана продукта, и смешивать не стоит.

```
little-helper-skills/
├── README.md                     # что это, установка, ссылка на Little Helper
├── LICENSE-MIT, LICENSE-APACHE   # как в основном репозитории
├── .claude-plugin/marketplace.json
└── .agents/skills/
    └── temporal-extract-compute/
        ├── SKILL.md
        ├── scripts/resolve.py           # TemporalExpr → ISO 8601 (zoneinfo), без LLM
        ├── scripts/check_weekdays.py    # пост-валидатор «пятница, 3 декабря»
        ├── references/temporal-expr-schema.json
        ├── references/ru-patterns.md    # «полдевятого», «к концу квартала»…
        └── assets/examples.jsonl        # 30–50 пар «текст + now → ожидаемый ответ»
```

```markdown
---
name: temporal-extract-compute
description: Turns dates and times in user text (Russian or English) into exact timestamps without letting the model do date arithmetic. Use when a task mentions deadlines, reminders, "next Thursday", "через полторы недели", time zones or recurring events, or when an answer states a weekday together with a date.
license: MIT OR Apache-2.0
compatibility: Needs Python 3.11+ (zoneinfo). No network.
metadata:
  author: little-helper
  version: "0.1"
  source: https://github.com/manyakhinie-beep/little-helper
---

# Dates: extract, then compute

Rule: never compute a date, weekday or duration in your head. Extract, then call the script.

## Steps
1. Get "now": run `date -Iseconds` and read the user's IANA time zone; ask if unknown.
2. Extract every temporal span into JSON per `references/temporal-expr-schema.json`
   (kind: absolute | relative | weekday | part_of_day | duration | range | recurrence | vague_deadline).
3. Resolve: `python scripts/resolve.py --now <iso> --tz <zone> < expr.json`.
4. If the script returns `ambiguous`, ask one short question (e.g. "this Friday or next?").
5. Echo the result as "Thu, 10 Dec, 14:00" and let the user confirm before saving.
6. Before sending any answer that pairs a weekday with a date, run `scripts/check_weekdays.py`.

## Edge cases
See `references/ru-patterns.md` (Russian colloquial forms) and the DST notes there.
```

## 4. Ограничения: GTD, другие методики и условия провайдеров

### 4.1 Товарные знаки David Allen Company

По данным [Trademarkia](https://www.trademarkia.com/docket-report/gtd-76615055) (агрегатор USPTO, сверено 01.12.2026; в самом USPTO TSDR не проверено) владелец — **Davidco B.V.**, статус всех знаков ниже — «Registered and renewed».

| Знак | Классы | Что это значит для нас |
|---|---|---|
| GTD (76615055; 86220415) | **009 (ПО)**, 016, 041 | Нельзя в названии продукта, модуля, навыка или листинга |
| GETTING THINGS DONE (76615693; 75942672) | **009**, 016; 041 | То же |
| GTD WEEKLY REVIEW (77336572) | **009**, 016 | Не называть так функцию; «еженедельный обзор» — общее слово, его можно |
| GTD CONNECT, GTD-Q, DAVID ALLEN COMPANY | 009/016/041 | Не использовать |
| HORIZONS OF FOCUS (77622609) | 041, 016 | **В `concept.md` §5.15 есть «Горизонты фокуса GTD»** → переименовать в «Уровни целей (0–5)» |
| THE NATURAL PLANNING MODEL (76614816) | 041 | **В §5.15 есть встроенный фреймворк «GTD Natural Planning Model»** → переименовать в «Планирование проекта: цель и принципы → образ результата → идеи → структура → следующие шаги» |
| MIND LIKE WATER; YOUR MIND IS FOR HAVING IDEAS, NOT HOLDING THEM; THERE ARE NO PROBLEMS, ONLY PROJECTS | 025/041 | Не использовать как слоганы |

Есть также британский знак GTD (UK00911251519). Его формат номера соответствует знакам, перенесённым из знака ЕС, так что вероятно существует и регистрация в ЕС (не проверено).

**Политика DAC.** На [gettingthingsdone.com](https://gettingthingsdone.com/terms-and-conditions) перечислены зарегистрированные знаки. Материалы сайта разрешено скачивать только для «personal, noncommercial home use». Публичных правил для разработчиков ПО я не нашёл. На форуме DAC на вопрос о слове «GTD» в домене ответили: правила использования есть, их выдаёт юридический отдел по запросу на `general@davidco.com`, ответ идёт долго ([форум](https://forum.gettingthingsdone.com/threads/domain-name-and-gtd-trademark.9765/)). Партнёрская программа для ПО существовала: у eProductivity статус «GTD Enabled»/«GTD Inside» ([fasteratwork.com](https://www.fasteratwork.com/eproductivity)), а для Things и OmniFocus DAC выпускала лицензированные руководства по настройке. Действует ли программа сейчас — не проверено.

**Как пишут другие приложения:**
- Cleartable: «Getting Things Done® and GTD® are registered trademarks of the David Allen Company. Cleartable is inspired by the methodology but is not affiliated with, sponsored by, or endorsed by the David Allen Company» ([terms](https://cleartable.app/terms.html)).
- Inbox0 в App Store: «implements David Allen's Getting Things Done® method… not affiliated with or endorsed by the David Allen Company».

**Авторское право.** Сама методика (идеи, порядок шагов) авторским правом не охраняется. В США прямо: «In no case does copyright protection … extend to any idea, procedure, process, system, method of operation» ([17 U.S.C. §102(b)](https://www.law.cornell.edu/uscode/text/17/102)); в ЕС и РФ принцип похожий (детально не проверено). Охраняются **тексты и изображения**: книга, Workflow Map, чек-листы DAC, формулировки вопросов обзора. Их нельзя копировать или пересказывать близко к тексту.

### 4.2 Другие методики

| Методика | Статус | Как использовать |
|---|---|---|
| **WOOP** | В материалах партнёров: «Gabriele Oettingen owns the copyright and registered trademark for WOOP, used with permission» ([пример](https://lyngblomsten.org/wp-content/uploads/2026/01/WFDC-Infographic-031625.pdf)). Номер регистрации и классы — не проверено. Официальный сайт [woopmylife.org](https://woopmylife.org/) принадлежит проф. Oettingen | Навык называть нейтрально, например `mental-contrasting-plans`. В тексте: «основано на методе WOOP® (G. Oettingen), woopmylife.org». Их картинки и формулировки не копировать |
| **12 Week Year** | Зарегистрирован: US 3728203, Brian P. Moran, LLC, класс 041 ([Justia](https://trademarks.justia.com/777/46/12-week-77746013.html)); есть платная сертификация | В продукте — «12-недельный цикл», в названии знак не использовать |
| **OKR** | Общепринятое сокращение (Bain, IBM, Adobe описывают его как общий термин). Регистрации, которую кто-то защищает, не нашёл (не проверено) | Можно использовать |
| **SMART** | Акроним из статьи G. Doran (1981) ([pdf](https://sswm.info/sites/default/files/reference_attachments/DORAN1~1.PDF)). Регистрации для целей не нашёл (не проверено) | Можно использовать |

### 4.3 Правила для нас

| Где | Можно | Нельзя |
|---|---|---|
| UI продукта | «Входящие», «Следующие действия», «Ожидаю», «Еженедельный обзор», «Цели», «Уровни целей», «Планирование проекта». Модуль — «Продуктивность и цели» | «GTD» в названиях экранов и модуля, «Natural Planning Model», «Horizons of Focus», «Mind like water» |
| Документация и README | Одно описательное упоминание: «модуль поддерживает практику Getting Things Done®» + дисклеймер | Обещать «официальный», «сертифицированный», «GTD-приложение» |
| Названия навыков (`name`) и листингов | `weekly-review-coach`, `inbox-processing`, `goal-frameworks-coach`, `mental-contrasting-plans` | `gtd-*`, `woop-*`, `12-week-year-*` |
| Описание навыка и теги | Описательное упоминание в теле: «works for people who practice Getting Things Done®». Тег `productivity`. Тег `gtd` — на грани; решаем консервативно и не ставим | Знак в заголовке, логотипы, цитаты из книги |
| Маркетинг (посты, Habr) | «Как я сделал агента для своей системы продуктивности (по мотивам GTD®)» | «GTD-агент», «лучшее GTD-приложение» |
| Цикл | «собрать → разобрать → разложить → пересмотреть → делать» (capture → clarify → organize → review → engage) — обычные глаголы, наш текст | Схема Workflow Map, вопросы обзора из книги дословно |

**Дисклеймер** (README, `SKILL.md`, листинг, страница «О программе»):

> Getting Things Done® and GTD® are registered trademarks of the David Allen Company. WOOP® is a trademark of Gabriele Oettingen. 12 Week Year® is a trademark of Brian P. Moran, LLC. Little Helper is not affiliated with, sponsored by, or endorsed by these owners.

Пометку ® у WOOP перед публикацией проверить по базе (статус не проверен). Если позже понадобится слово «GTD» в названии продукта или навыка, сначала запросить правила у DAC (`general@davidco.com`), а не действовать по умолчанию.

### 4.4 Условия провайдеров и наша лицензия

- **Sign in with ChatGPT.** Документация по использованию плана написана для «open-source and locally hosted apps»; для «paid or remotely hosted app» нужна interest form ([OpenAI](https://developers.openai.com/siwc/token-sharing-open-source)). Навык-руководство — это документация, а не приложение, поэтому продавать его не запрещено. Но платный навык, который учит встраивать SIWC в платный или hosted-продукт без interest form, подталкивает покупателя к нарушению. Значит, навык бесплатный, и в нём есть явное предупреждение. Слова «ChatGPT» и «Sign in with ChatGPT» — только описательно; бренд-гайд OpenAI не проверен.
- **Kimi Code.** Подписка — только для интерактивного использования. Запрещено перепродавать «access or capabilities as a service», маскировать клиента и запускать «non-interactive automation» ([guidelines](https://www.kimi.ai/help/kimi-code/community-guidelines)). Никакой навык не должен советовать подписочный ключ для cron, фоновых задач или пакетной обработки и не должен подделывать User-Agent.
- **Anthropic.** Нельзя направлять запросы через логины Free/Pro/Max в стороннем ПО (см. `competitive-and-career.md` §2.4). Навыки этого не делают: они работают внутри агента пользователя.
- **Наша лицензия MIT OR Apache-2.0.** Мы правообладатели и можем продавать навыки, сделанные по нашему коду и документам. Если в навык попадает код из репозитория, приложить текст лицензии (MIT требует notice; Apache-2.0 — копию лицензии и NOTICE, если он есть). Любой другой человек тоже может законно упаковать наш MIT-код в навык и продать его — это свойство лицензии, защиты от этого нет. Чужие MIT-навыки (OpenSpec) можно включать с сохранением авторства, но выставлять их на Agensi как свои нельзя: ToS 6.3 требует быть автором или иметь права, а запрет перепродажи у Agensi противоречит духу открытой лицензии.
- **Что не загружать:** приватные данные, реальные ключи, файлы из `~/.codex`, примеры с личными письмами и календарём. Agensi сканирует секреты, но ответственность всё равно на нас.

## 5. Продвижение

**Где пользователи навыков** (в скобках — какой навык куда):
- **GitHub:** README с GIF, теги `agent-skills`, `claude-code`, `codex`, `skill-md`; skills.sh подхватит навык после первых `npx skills add`.
- **Reddit:** r/ClaudeAI, r/ClaudeCode, r/codex, r/LocalLLaMA (навык про даты — для малых моделей), r/rust (только навыки 2, 5, 10, по правилам саморекламы сабреддита), r/productivity и r/gtd (навыки 7–8, только с дисклеймером и без слова GTD в заголовке).
- **Хабр и Telegram-каналы про ИИ-агентов на русском:** у русскоязычного автора здесь преимущество. Навык про даты RU/EN — естественный повод для статьи.
- **X/Bluesky:** короткие демо.
- **Hacker News (Show HN):** только для самого Little Helper, не для отдельных навыков.

**Воронка.** Бесплатный навык → README навыка («часть Little Helper — локального агента на Rust») → репозиторий LH → звезда, issue, подписка. На Agensi воронка возможна только через профиль автора (ссылка на GitHub разрешена), а не через листинг (ToS 6.3A).

**SEO.**
- Описание навыка — это одновременно триггер для агента и поисковый текст. Писать задачами пользователя: «resolve relative dates», «edit xlsx without breaking formulas», «sandbox agent shell commands».
- Отдельная страница-README на каждый навык с разделом «Problem → Example → Install (Claude Code / Codex / Gemini CLI)».
- Кросспост на dev.to или Medium со ссылкой на репозиторий как первоисточник.

**Демо.** GIF длиной 20–40 секунд, записанные `vhs` или asciinema: «модель ошиблась с днём недели → с навыком правильно»; «правка XLSX: 17 из 19 частей zip не изменились, превью до и после».

**Партнёрская ссылка Agensi.** Ставить только там, где мы уже рекомендуем свой платный навык на Agensi, с раскрытием «affiliate link». Спамить ей нельзя: это запрещено и ToS Agensi, и правилами сабреддитов. Ожидаемый доход — около нуля, поэтому не стоит усилий сверх одной строки в профиле.

**Что измерять** (раз в 2 недели, табличка в журнале Task):

| Метрика | Источник |
|---|---|
| Установки навыков | skills.sh, `npx skills` telemetry |
| Звёзды, клоны и источники трафика репозиториев навыков и LH | GitHub Insights → Traffic (хранит 14 дней, снимать вручную) |
| Переходы «навык → LH» | Referrers в Traffic у LH |
| Просмотры → корзина → покупки, возвраты | Agensi Creator Studio |
| Партнёрские клики и рефералы | Agensi Dashboard → Affiliate |
| Затраченные часы | Свой учёт; главный ограничитель |
| Качественные сигналы | issues, вопросы, упоминания, предложения работы |

## 6. Потенциал монетизации

**Данных о продажах навыков почти нет.** Есть одна проверенная точка — оборот Agensi по TrustMRR — и несколько заявлений продавцов без проверки (BigIdeasDB). Поэтому ниже показана арифметика с явными допущениями.

**Ограничение сверху (Agensi целиком).** Покупатели тратят $911–3 037 за 30 дней (§2.3). Авторам из этого достаётся ≤ 70 %, то есть $640–2 130 на 5 000+ авторов. Даже если 80 % денег получают топ-50 авторов, это $10–34 в месяц на каждого из них.

**Один платный навык на Agensi** (например, `xlsx-surgical-edit` за $9, автору $6,30 с продажи):

| Сценарий | Допущения (не проверено, публичной статистики просмотров листинга нет) | Продаж в месяц | Автору в месяц |
|---|---|---|---|
| Пессимистичный | 50 просмотров, 0–1 % конверсия | 0 | $0 |
| Базовый | 300 просмотров, 1 % | 3 | ≈ $19 |
| Оптимистичный | 1 500 просмотров, 2 %, цена $12 ($8,40 автору) | 30 | ≈ $252 — это ~8–28 % оборота **всей** платформы, поэтому маловероятно |

Партнёрская комиссия: 10 привлечённых пользователей × $10 покупок × 20 % = $20 за 6 месяцев (допущение).

**Прямая продажа (Gumroad, 10 % + $0,50).** С цены $15 автор получает $13 (до налогов). Без своей аудитории — ориентир ~0. У продавцов, которые сообщают о тысячах долларов, аудитория была до запуска ([BigIdeasDB](https://bigideasdb.com/how-to-sell-claude-skills): «sellers who report revenue all had an audience first»). Сейчас у репозитория LH 0 звёзд.

**Альтернативная стоимость.** Один платный навык до продаваемого качества — 4–6 дней, то есть 32–48 часов. При условной ставке $X в час окупаемость наступает через $X·40 / $6,30 продаж. При допущении $20 в час это ≈ 127 продаж по $9, что больше месячного оборота всего Agensi ($911 / $9 ≈ 101 продажа). Эти же 40 часов — почти неделя Ф1 (до закрытия Ф1 остались autostart и desktop shell).

**Деньги против карьеры.** Открытые навыки на GitHub дают проверяемые артефакты с кодом, тестами и ADR, которые подтверждают «клинья» из `competitive-and-career.md` (даты, офис, песочница, ToS-aware routing), и материал для статей. Листинг на Agensi закрыт, ссылаться из него нельзя, и для резюме он почти бесполезен. Поэтому основная ценность — карьерная, а Agensi — недорогой эксперимент, чтобы проверить спрос.

## 7. План действий

| Когда | Шаг | Время |
|---|---|---|
| Сегодня–завтра | Отправить ответ на письмо (ниже). На Agensi не регистрироваться до ответа | 15 мин |
| Сегодня–завтра | Переименовать в `concept.md` «GTD Natural Planning Model» и «Горизонты фокуса GTD», добавить дисклеймер в README (отдельным коммитом, после решения заказчика) | 1 ч |
| Неделя 1 | Публичный репозиторий `little-helper-skills`: навыки `temporal-extract-compute` и `openspec-rust-sdd`, `skills-ref validate`, проверка в Claude Code, Codex и Gemini CLI, `marketplace.json`, GIF | 3–4 дня |
| Неделя 2 | Пост на Хабре (даты RU/EN на малых моделях) и в r/LocalLLaMA / r/ClaudeAI; ссылки на LH. Если ответы Agensi получены и приемлемы — создать аккаунт и проверить выплаты для своей страны | 1 день |
| **Решение 1** (конец недели 2) | Есть ли установки и звёзды? Ответил ли Agensi на вопросы 2–5? Если ответа нет или выплаты недоступны — Agensi пропускаем | — |
| Недели 3–4 | Один платный навык **только для Agensi**, которого нет бесплатно на GitHub: `xlsx-surgical-edit` или `goal-frameworks-coach` (нейтральные имена, дисклеймер). Цена $9–12. Плюс бесплатно на GitHub ещё `llm-record-replay-tests` или `agent-shell-sandbox` | 4–6 дней |
| **Решение 2** (через 60 дней после листинга) | Меньше 5 продаж → снять ставку на продажи и оставить только открытые навыки. 5–30 продаж → второй платный навык. Больше → подумать о подписке или пакете | — |
| Постоянно | Не больше 2–3 дней в месяц на навыки, пока не закрыт Ф1. Пересматривать `provider-terms-routing` раз в квартал | — |

**Чего не делать:**
- не давать эксклюзивных прав и не подписывать ничего сверх ToS;
- не загружать приватные данные, ключи, `auth.json`, реальные письма и таблицы;
- не ставить GTD, Getting Things Done, WOOP, 12 Week Year, Natural Planning Model, Horizons of Focus в названия, заголовки и теги;
- не продавать на Agensi то, что лежит бесплатно в нашем репозитории (ToS 6.3A и здравый смысл), и не перепродавать навыки OpenSpec;
- не продавать навыки, которые обходят условия провайдеров (подписочные ключи в фоне, маскировка клиента);
- не рассылать партнёрскую ссылку и не использовать данные GitHub для холодных писем;
- не тратить время Ф1 на маркетплейсы.

### Черновик ответа (English)

> Subject: Re: Listing skills on Agensi
>
> Hi Joeri,
>
> Thanks for reaching out. I'm considering publishing a few agent skills, mostly as open SKILL.md folders on GitHub, and possibly one paid skill. Before I decide, I read your Terms of Service (last updated November 27, 2026) and have a few questions:
>
> 1. Traffic: could you share where the 150,000 monthly visitors figure comes from, and typical monthly views and conversion for a developer-tools listing?
> 2. Free skills: Section 4.4 says an agent must be signed in to Agensi to use any skill, free or paid. Is there any way for users to install a free skill without an Agensi account?
> 3. Section 6.3A: may a listing say that a skill comes from an open-source project, and is it acceptable if a related, different skill is available for free on GitHub? I understand a GitHub link is allowed on the creator profile only — is that right?
> 4. Section 6.5: can I permanently opt a skill out of the Agensi tools that may be added automatically?
> 5. If I unlist a paid skill, how long do existing buyers keep access?
> 6. Payouts: is Stripe Connect available for creators in my country, or would it be USDC through Zoneless only?
> 7. To confirm the 90% figure: it is the 70% creator share plus the 20% affiliate commission, only on purchases by users who sign up through my link, for 6 months — correct?
>
> Also, out of curiosity: how did you come across the project?
>
> Best regards,
> Igor
