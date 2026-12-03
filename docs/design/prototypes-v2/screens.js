/* Little Helper prototypes v2 — fake data and screen rendering (no framework).
   Each screen is a function returning HTML; state lives in LH.state (app.js).
   Source of every change: docs/design/ux-research-2026-12.md (§2, §5, §6, §11 P0/P1, §12). */
(function () {
  "use strict";
  const LH = (window.LH = window.LH || {});

  // ---------- icons: 16×16 outline (v1 set + v2 additions) ----------
  const P = {
    today: '<circle cx="8" cy="8" r="3"/><path d="M8 1.5v1.5M8 13v1.5M1.5 8H3M13 8h1.5M3.4 3.4l1 1M11.6 11.6l1 1M3.4 12.6l1-1M11.6 4.4l1-1"/>',
    inbox: '<path d="M2 9h3l1 2h4l1-2h3"/><path d="M3.6 3h8.8L14 9v3.5a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V9z"/>',
    next: '<path d="M6.5 4h7.5M6.5 8h7.5M6.5 12h7.5"/><path d="M2 4l1 1 1.6-2M2 8.5h2.5M2 12.5h2.5"/>',
    goals: '<circle cx="8" cy="8" r="6"/><circle cx="8" cy="8" r="3.2"/><circle cx="8" cy="8" r=".6"/>',
    chat: '<path d="M3 2.5h10a1 1 0 0 1 1 1V10a1 1 0 0 1-1 1H7.5L4.5 13.5V11H3a1 1 0 0 1-1-1V3.5a1 1 0 0 1 1-1z"/>',
    memory: '<path d="M8 2 2 5l6 3 6-3z"/><path d="M2 8l6 3 6-3M2 11l6 3 6-3"/>',
    settings: '<path d="M2 4h6M11 4h3M2 8h2M7 8h7M2 12h8M13 12h1"/><circle cx="9.5" cy="4" r="1.5"/><circle cx="5.5" cy="8" r="1.5"/><circle cx="11.5" cy="12" r="1.5"/>',
    system: '<circle cx="6" cy="6" r="3"/><path d="M6 1.5V3M6 9v1.5M1.5 6H3M9 6h1.5"/><path d="M9.5 9.5 14 14M11.5 14 14 11.5"/>',
    activity: '<path d="M1.5 8.5h3l2-5 3 9 2-4h3"/>',
    models: '<rect x="4" y="4" width="8" height="8" rx="1"/><path d="M6.5 6.5h3v3h-3zM6 1.5V4M10 1.5V4M6 12v2.5M10 12v2.5M1.5 6H4M1.5 10H4M12 6h2.5M12 10h2.5"/>',
    permissions: '<path d="M8 1.5 3 3.5v4c0 3.2 2.1 5.6 5 7 2.9-1.4 5-3.8 5-7v-4z"/><path d="M6 8l1.5 1.5L10.5 6.5"/>',
    mcplog: '<path d="M6 1.5v3M10 1.5v3M4 4.5h8v3a4 4 0 0 1-8 0zM8 11.5v3"/>',
    search: '<circle cx="7" cy="7" r="4.5"/><path d="M10.4 10.4 14 14"/>',
    memdebug: '<circle cx="7" cy="7" r="4.5"/><path d="M10.4 10.4 14 14M5.5 7h3M7 5.5v3"/>',
    projects: '<path d="M2 4.5a1 1 0 0 1 1-1h3.2l1.3 1.5H13a1 1 0 0 1 1 1V12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1z"/>',
    person: '<circle cx="8" cy="5.5" r="2.5"/><path d="M3 13.5c.6-2.6 2.6-4 5-4s4.4 1.4 5 4"/>',
    people: '<circle cx="6" cy="5.5" r="2.2"/><path d="M1.8 13c.5-2.3 2.1-3.5 4.2-3.5s3.7 1.2 4.2 3.5"/><path d="M10.5 3.6a2.2 2.2 0 0 1 0 4M12 9.8c1.2.5 2 1.6 2.3 3.2"/>',
    fact: '<path d="M4 2h6l3 3v9H4z"/><path d="M10 2v3h3M6.5 8h4M6.5 10.5h4"/>',
    doc: '<path d="M4 2h6l3 3v9H4z"/><path d="M10 2v3h3"/>',
    cmd: '<path d="M4 6l3 2-3 2M8.5 11h3.5"/><rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/>',
    overview: '<rect x="2" y="2" width="5" height="5" rx="1"/><rect x="9" y="2" width="5" height="5" rx="1"/><rect x="2" y="9" width="5" height="5" rx="1"/><rect x="9" y="9" width="5" height="5" rx="1"/>',
    wizard: '<path d="M2.5 13.5 10 6M9 3.5l.5-1.5.5 1.5 1.5.5-1.5.5-.5 1.5-.5-1.5L7.5 4zM12.5 8l.3-.8.3.8.8.3-.8.3-.3.8-.3-.8-.8-.3z"/>',
    states: '<path d="M8 2 1.5 13.5h13z"/><path d="M8 6.5v3.5M8 12v.01"/>',
    service: '<path d="M8 1.5v3M8 11.5v3M1.5 8h3M11.5 8h3"/><circle cx="8" cy="8" r="3.5"/>',
    key: '<circle cx="5" cy="11" r="3"/><path d="M7.2 8.8 13.5 2.5M11 5l1.8 1.8M9.5 6.5l1.2 1.2"/>',
    tg: '<path d="M14 2.5 1.8 7.3c-.5.2-.5.9 0 1l3 1 1.2 3.6c.1.4.6.5.9.2l1.7-1.6 3.1 2.3c.4.3.9.1 1-.4L14.5 3c.1-.4-.2-.7-.5-.5z"/><path d="M4.8 9.3 11 5.5"/>',
    lock: '<rect x="3" y="7" width="10" height="7" rx="1.5"/><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2"/>',
    cal: '<rect x="2" y="3" width="12" height="11" rx="1.5"/><path d="M2 6.5h12M5.5 1.5v3M10.5 1.5v3"/>',
    cloud: '<path d="M4.5 12.5a3 3 0 0 1-.3-6 4 4 0 0 1 7.6 1 2.5 2.5 0 0 1-.3 5z"/>',
    mac: '<rect x="2" y="3" width="12" height="8" rx="1"/><path d="M6 14h4M8 11v3"/>',
    wifi: '<path d="M1.5 6a9.5 9.5 0 0 1 13 0M3.8 8.6a6.2 6.2 0 0 1 8.4 0M6.1 11.1a2.9 2.9 0 0 1 3.8 0"/><path d="M2 2l12 12"/>',
    bolt: '<path d="M9 1.5 3 9h5l-1 5.5L13 7H8z"/>',
    plus: '<path d="M8 3v10M3 8h10"/>',
    close: '<path d="M4 4l8 8M12 4l-8 8"/>',
    send: '<path d="M8 13V3M3.5 7.5 8 3l4.5 4.5"/>',
    pin: '<path d="M9.5 2 14 6.5l-2.5.8-2.5 2.5.3 3L8 14 2 8l1.2-1.3 3 .3 2.5-2.5z"/>',
    stop: '<rect x="4" y="4" width="8" height="8" rx="1.5"/>',
    sidebar: '<rect x="2" y="3" width="12" height="10" rx="1.5"/><path d="M6 3v10"/>',
    back: '<path d="M10 3 5 8l5 5"/>',
    more: '<circle cx="3.5" cy="8" r=".9"/><circle cx="8" cy="8" r=".9"/><circle cx="12.5" cy="8" r=".9"/>',
    bell: '<path d="M4 11V7a4 4 0 0 1 8 0v4l1 1.5H3zM6.5 14h3"/>',
    undo: '<path d="M5 3 2 6l3 3"/><path d="M2 6h7a4 4 0 0 1 0 8H6"/>',
    check: '<path d="M3 8.5 6.5 12 13 4.5"/>',
    sparkle: '<path d="M8 1.5 9.4 6.6 14.5 8l-5.1 1.4L8 14.5 6.6 9.4 1.5 8l5.1-1.4z"/>',
    link: '<path d="M6.5 9.5 9.5 6.5M7 4.5l1-1a2.8 2.8 0 0 1 4 4l-1 1M9 11.5l-1 1a2.8 2.8 0 0 1-4-4l1-1"/>',
  };
  const icon = (n) => `<svg viewBox="0 0 16 16" aria-hidden="true">${P[n] || ""}</svg>`;
  LH.icon = icon;
  const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  LH.esc = esc;
  const kbd = (k) => `<span class="kbd">${k}</span>`;
  const X = (html) => `<span class="x-only">${html}</span>`;

  // ---------- screen registry ----------
  // nav: "main" = sidebar (Simple + Extended), "sys" = Extended only, "bottom" = Settings, null = reached from elsewhere
  LH.screens = [
    { id: "overview", title: "Что изменилось", icon: "overview", nav: null, group: "proto" },
    { id: "wizard", title: "Первый запуск", icon: "wizard", nav: null, group: "proto", p: "P0-1", check: "Дойти до первого ответа за 2 минуты без Терминала. Понятен ли текст про окно связки ключей до системного окна?" },
    { id: "today", title: "Сегодня", icon: "today", nav: "main", key: "1", prod: true, check: "Каркас v2: 6 пунктов в Простом, «Система» в Расширенном. Здесь же карточка «Итоги недели» и «Подготовиться» у встречи. Переключите «Служба: устарела» — баннер вместо экрана-заглушки." },
    { id: "inbox", title: "Входящие", icon: "inbox", nav: "main", key: "2", prod: true, check: "Поле «Записать мысль…» сверху. После «Принять» — строка «2 дела добавлены · Открыть · Отменить» вместо молчаливого исчезновения." },
    { id: "chat", title: "Чат", icon: "chat", nav: "main", key: "3", check: "Одобрения: «Сделано · Отменить» во «Встрече с Иваном» (0 карточек вместо 4), одна карточка на ход «Разрешить все (3)» в «Отчёт Q4 — бюджет». Организация: «Новый чат» (⌘N), разговоры по проектам, поиск, «…» — переименовать, переместить, закрепить, в архив, удалить с отменой; чип проекта в шапке." },
    { id: "projects", title: "Проекты", icon: "projects", nav: "main", key: "4", check: "Одно понятие «Проект»; git-детали только в Расширенном. У каждого проекта — «Новый чат» и число разговоров." },
    { id: "project", title: "Проект: Сайт студии", icon: "projects", nav: null, parent: "projects", check: "Вкладка «Разговоры»: название, время последнего сообщения, модель. «Новый чат» в шапке — разговор сразу в этом проекте." },
    { id: "goals", title: "Цели", icon: "goals", nav: "main", key: "5", prod: true, goals: true, check: "Без изменений по сути — только место в навигации." },
    { id: "memory", title: "Память", icon: "memory", nav: "main", key: "6", check: "Вкладки «Факты · Люди · Предложено запомнить». У факта одна кнопка «Исправить» и меню «…»; «Удалить навсегда» — только в меню и с подтверждением." },
    { id: "person", title: "Человек: Иван Петров", icon: "person", nav: null, parent: "memory", check: "Сначала чтение, ввод по кнопке. «Подготовиться к встрече» собирает: что известно, чего ждём, последние разговоры. «Упоминается в» — обратные ссылки." },
    { id: "search", title: "Поиск: все результаты", icon: "search", nav: null, check: "Единый поиск: люди (в том числе по имени без фамилии), факты, разговоры, дела, цели, документы, команды. Нажмите ⌘K и наберите «Иван», «ивн» не найдётся — нечёткое совпадение только по началу слов." },
    { id: "system", title: "Система", icon: "system", nav: "sys", key: "7", check: "Шесть экранов Расширенного режима — вкладки одного пункта. Колонка 7 + Настройки вместо 16 + Настройки." },
    { id: "settings", title: "Настройки", icon: "settings", nav: "bottom", key: ",", check: "«Ключи и Telegram»: ключи без Терминала, привязка бота по QR и ссылке. «Служба и обновления»: версия, перезапуск, отчёт для разработчика." },
    { id: "states", title: "Ошибки и пустые состояния", icon: "states", nav: null, group: "proto", p: "P0-3", check: "У каждого состояния — что случилось человеческим языком и одно действие. Коды и детали — только в Расширенном." },
  ];
  LH.screen = (id) => LH.screens.find((s) => s.id === id);

  // ---------- fake data ----------
  const D = (LH.data = {
    today: "Пт, 4 декабря",
    events: [
      { t: "09:30–09:45", title: "Планёрка", past: true },
      { t: "12:00–13:00", title: "Обед с Олегом", where: "Кафе «Хлеб и вино»", past: true },
      { now: "Сейчас 13:20" },
      { t: "15:00–15:45", title: "Встреча с Иваном Петровым: сайт студии", where: "Zoom", person: "ivan" },
      { t: "18:30–19:30", title: "Тренировка: интервалы", where: "Стадион" },
    ],
    tasks: [
      { id: 1, title: "Отправить Анне план отчёта Q4", ctx: "@компьютер", due: "срок сегодня", min: "25 мин" },
      { id: 2, title: "Найти портфолио дизайнеров для Ивана", ctx: "@компьютер", due: "", min: "30 мин", fresh: true },
      { id: 3, title: "Позвонить в клинику, перенести приём", ctx: "@телефон", due: "", min: "5 мин" },
      { id: 4, title: "Прочитать замечания юриста к договору аренды", ctx: "@компьютер", due: "до пн", min: "20 мин" },
      { id: 5, title: "Купить батарейки для датчиков дыма", ctx: "@город", due: "", min: "10 мин" },
    ],
    inbox: [
      { id: "i1", raw: "купить подарок маме до пятницы, позвонить Олегу насчёт договора после обеда", src: "Telegram · 08:14", parts: [["Дело", "Купить подарок маме", "до пт, 11 дек."], ["Дело", "Позвонить Олегу насчёт договора", "сегодня после 14:00"]] },
      { id: "i2", raw: "посмотреть курс по фигме, который советовал Иван", src: "⌥⇧Space · вчера", parts: [["Когда-нибудь", "Курс по Figma (совет Ивана Петрова)", "без срока"]] },
      { id: "i3", raw: "номер страховки квартиры 7731-0042", src: "Чат · вчера", parts: [["Справка", "Номер страховки квартиры: 7731-0042", "в проект «Квартира»"]] },
    ],
    threads: [
      { id: "t1", title: "Встреча с Иваном", sub: "Сделано: встреча, факт, напоминание, дело", when: "13:12", project: "p1", model: "gpt-6-luna", text: "дизайнер портфолио напомни" },
      { id: "t2", title: "Отчёт Q4 — бюджет", sub: "Нужно решение: 3 действия", when: "12:40", project: "p2", model: "gpt-6-luna", text: "budget.xlsx итог письмо Анне выгрузка" },
      { id: "t4", title: "План на неделю", sub: "Итоги недели: 14 дел закрыто", when: "пн", project: null, model: "gpt-6-luna", pinned: true, text: "итоги неделя дела" },
      { id: "t6", title: "Бриф для дизайнера", sub: "Черновик брифа на 2 страницы", when: "вчера", project: "p1", model: "kimi-k3", text: "бриф сайт главная страница бюджет" },
      { id: "t3", title: "Подарок маме", sub: "Три идеи до 5 000 ₽", when: "вчера", project: null, model: "gpt-6-luna", text: "подарок мама идеи" },
      { id: "t7", title: "Смета кухни от Олега", sub: "Сравнил с прошлой сметой: +12%", when: "1 дек.", project: "p3", model: "gpt-6-luna", text: "смета кухня Олег ремонт" },
      { id: "t8", title: "Письмо Анне о сроках", sub: "Вариант письма с переносом на 12 дек.", when: "30 ноя", project: "p2", model: "qwen3.5:4b", text: "письмо Анна сроки отчёт" },
      { id: "t5", title: "Полумарафон к маю", sub: "План на 12 недель", when: "28 ноя", project: null, model: "gpt-6-luna", text: "бег полумарафон тренировки" },
      { id: "t9", title: "Старый план ремонта", sub: "Архив: смета 2025 года", when: "12 окт.", project: "p3", model: "gpt-6-luna", archived: true, text: "ремонт смета" },
    ],
    facts: [
      { id: 1, text: "Пью чай без сахара, кофе не пью", src: "из чата, 12 ноя.", pinned: true },
      { id: 2, text: "Отчёты по работе оформляю по ГОСТ 7.32", src: "«запомни», 2 дек." },
      { id: 3, text: "Иван Петров ищет дизайнера для сайта студии «Линия»", src: "из чата, сегодня 13:12", person: "ivan" },
      { id: 4, text: "Анна Смирнова — руководитель, отчёт Q4 сдаю ей", src: "из почты, 20 ноя.", person: "anna" },
      { id: 5, text: "Тренируюсь к полумарафону в мае, 3 раза в неделю", src: "цель «Полумарафон», 28 ноя." },
      { id: 6, text: "Олег — подрядчик по ремонту кухни, смета до 10 дек.", src: "из чата, 1 дек.", person: "oleg" },
    ],
    suggested: [
      { id: "s1", text: "Иван Петров предпочитает созвоны по утрам", src: "из разговора «Встреча с Иваном»" },
      { id: "s2", text: "Дочь Маша ходит на плавание по вторникам", src: "из Telegram, 2 дек." },
    ],
    people: [
      { id: "ivan", name: "Иван Петров", role: "Дизайн-студия «Линия»", last: "сегодня", wait: 1, meet: "встреча сегодня 15:00" },
      { id: "anna", name: "Анна Смирнова", role: "Руководитель", last: "вчера", wait: 0, meet: "" },
      { id: "oleg", name: "Олег Кузнецов", role: "Подрядчик, ремонт кухни", last: "1 дек.", wait: 1, meet: "" },
      { id: "ivana", name: "Ивана Ковач", role: "Коллега из Белграда", last: "15 ноя.", wait: 0, meet: "" },
      { id: "maria", name: "Мария Иванова", role: "Бухгалтер", last: "2 ноя.", wait: 0, meet: "" },
      { id: "masha", name: "Маша", role: "Дочь", last: "вчера", wait: 0, meet: "" },
    ],
    projects: [
      { id: "p1", title: "Сайт студии", desc: "Новый сайт для студии Ивана: бриф, дизайнер, запуск до февраля", files: 6, tasks: 3, saved: true, git: "main · 3 коммита сегодня · origin: github.com/marina/site-brief" },
      { id: "p2", title: "Отчёт Q4", desc: "Квартальный отчёт для Анны, сдать 15 декабря", files: 12, tasks: 4, saved: false, git: "main · 2 файла не сохранены · origin: github.com/marina/q4-report" },
      { id: "p3", title: "Квартира", desc: "Ремонт кухни, страховка, счета. Многошаговое дело без папки", files: 0, tasks: 2, saved: true, git: "папки нет" },
    ],
    goals: [
      { title: "Пробежать полумарафон к 17 мая", status: "В графике", pct: 34, plan: 30, next: "Интервалы сегодня в 18:30" },
      { title: "Английский B2 к сентябрю", status: "Отстаёт", pct: 18, plan: 40, next: "20 минут Anki — не было 9 дней" },
    ],
  });

  // ---------- search index for ⌘K and the full results page ----------
  LH.index = [
    ...D.people.map((p) => ({ type: "people", title: p.name, sub: p.role + (p.meet ? " · " + p.meet : ""), go: p.id === "ivan" ? "person" : "memory", icon: "person" })),
    ...D.facts.map((f) => ({ type: "facts", title: f.text, sub: f.src, go: "memory", icon: "fact" })),
    { type: "facts", title: "У Ивана Петрова двое детей, сын учится в 5 классе", sub: "из чата, 10 окт.", go: "person", icon: "fact" },
    ...D.threads.filter((t) => !t.archived).map((t) => ({ type: "threads", title: t.title, sub: (t.project ? D.projects.find((p) => p.id === t.project).title : "Без проекта") + " · " + t.when, go: "chat", thread: t.id, text: t.text, icon: "chat" })),
    { type: "threads", title: "Как ответить Ивану про сроки", sub: "28 ноя.", go: "chat", icon: "chat" },
    ...D.tasks.map((t) => ({ type: "tasks", title: t.title, sub: [t.ctx, t.due].filter(Boolean).join(" · "), go: "today", icon: "next" })),
    { type: "tasks", title: "Написать Ивану про дизайнера", sub: "напоминание · пн, 7 дек., 10:00", go: "today", icon: "bell" },
    ...D.goals.map((g) => ({ type: "goals", title: g.title, sub: g.status + " · " + g.pct + "%", go: "goals", icon: "goals" })),
    { type: "docs", title: "Бриф сайта — Иван.docx", sub: "Сайт студии · стр. 2: «бюджет до 400 тыс.»", go: "projects", icon: "doc" },
    { type: "docs", title: "budget.xlsx", sub: "Отчёт Q4 · Лист1!B14", go: "projects", icon: "doc" },
    { type: "docs", title: "Договор аренды — замечания.pdf", sub: "Квартира · стр. 4", go: "projects", icon: "doc" },
  ];
  LH.types = [
    ["people", "Люди"], ["facts", "Факты"], ["threads", "Разговоры"], ["tasks", "Дела и напоминания"], ["goals", "Цели"], ["docs", "Документы"], ["cmds", "Команды"],
  ];

  // ---------- helpers ----------
  const S = () => LH.state;
  const head = (title, lead, right = "") => `<div class="screen-head"><div><h1 class="t-display">${title}</h1>${lead ? `<p class="lead">${lead}</p>` : ""}</div>${right ? `<div class="btn-row">${right}</div>` : ""}</div>`;
  const initials = (n) => n.split(" ").map((w) => w[0]).slice(0, 2).join("");
  // QR-like pattern (illustrative, not a real code): finder squares + deterministic noise
  function qr(seed) {
    const n = 25;
    let h = 0;
    for (const c of seed) h = (h * 31 + c.charCodeAt(0)) >>> 0;
    const rnd = () => ((h = (h * 1103515245 + 12345) >>> 0) >>> 16) & 1;
    const cells = [];
    const finder = (x, y) => x < 7 && y < 7 || x >= n - 7 && y < 7 || x < 7 && y >= n - 7;
    for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) {
      let on;
      if (finder(x, y)) {
        const fx = x >= n - 7 ? x - (n - 7) : x, fy = y >= n - 7 ? y - (n - 7) : y;
        on = fx === 0 || fx === 6 || fy === 0 || fy === 6 || (fx >= 2 && fx <= 4 && fy >= 2 && fy <= 4);
      } else if (x === 7 || y === 7 || (x === n - 8 && y < 8) || (y === n - 8 && x < 8)) on = false;
      else on = rnd();
      if (on) cells.push(`<rect x="${x}" y="${y}" width="1" height="1"/>`);
    }
    return `<svg viewBox="0 0 ${n} ${n}" shape-rendering="crispEdges" role="img" aria-label="QR-код для привязки бота (пример)">${cells.join("")}</svg>`;
  }

  // ---------- overview ----------
  function overview() {
    const card = (id, p, what, items) => {
      const s = LH.screen(id);
      return `<button class="card click ov-card" data-go="${id}"><h3>${icon(s.icon)}${s.title}${p ? `<span class="badge ${p.startsWith("P0") ? "warning" : "outline"} p0">${p}</span>` : ""}</h3><p>${what}</p>${items ? `<ul>${items.map((i) => `<li>${i}</li>`).join("")}</ul>` : ""}</button>`;
    };
    return `<div class="screen wide">
      ${head("Прототипы v2", "7 экранов из §12 исследования UX плюс задачи P0-1, P0-2, P0-4 и P0-6. Данные выдуманные; всё кликабельно. Переключатели сверху: режим, тема, состояние службы.")}
      <div class="cmp">
        <div class="card"><h3>Пунктов в колонке</h3><div class="big">6 + Настройки</div><div class="muted small">было 10 + Настройки в Простом; в Расширенном 7 вместо 16</div></div>
        <div class="card"><h3>Карточек на фразу «Встретил Ивана… напомни… добавь задачу»</h3><div class="big">0</div><div class="muted small">было 4; вместо них строка «Сделано · Отменить всё»</div></div>
        <div class="card"><h3>Шагов в Терминале при первом запуске</h3><div class="big">0</div><div class="muted small">было 2: вход в ChatGPT и календарь</div></div>
        <div class="card"><h3>⌘K «Иван»</h3><div class="big">Иван Петров</div><div class="muted small">было: «Скрыть боковую панель» и поиск по документам</div></div>
      </div>
      <div class="section"><div class="section-head"><h2 class="t-section">Что открыть</h2><span class="muted small">порядок — как в §12</span></div>
      <div class="ov-grid">
        ${card("wizard", "P0-1", "Мастер из 5 шагов: служба с объяснением окна Keychain, вход через ChatGPT или ключ, модель, модули и календарь, три пробных запроса.")}
        ${card("today", "P1-1", "Каркас и навигация v2. Баннер «Обновить службу» (P0-2) — переключите «Служба: устарела» сверху.", ["карточка «Итоги недели»", "«Подготовиться» у встречи"])}
        ${card("search", "P0-4", "Единый поиск ⌘K: люди по имени, факты, разговоры, дела, цели, документы, команды; «Записать: …» и «Спросить».")}
        ${card("chat", "P1-2", "Новая модель одобрений: «Сделано · Отменить» для обратимого и одна карточка на ход для остального.", ["человеческие заголовки вместо имён инструментов", "«Разрешать в этом проекте» вместо «в ветке»", "разговоры по проектам, «Новый чат» (⌘N), поиск, архив, «…»: переименовать, переместить, закрепить, удалить с отменой"])}
        ${card("person", "P1-6", "Карточка человека: сначала чтение, «Подготовиться к встрече», «Упоминается в».")}
        ${card("settings", "P0-6", "Настройки → Ключи и Telegram (QR) и Служба и обновления (P0-2).")}
        ${card("states", "P0-3", "Ошибки и пустые состояния: каждое с одним действием; «было» под каждым.")}
        ${card("memory", "P1-5", "Память с вкладками «Факты · Люди · Предложено запомнить», меню «…» у факта.")}
        ${card("inbox", "P1-4", "Поле «Записать мысль…» и отклик после разбора.")}
      </div></div>
      <div class="section"><h2 class="t-section">Как читать</h2>
        <p class="muted" style="max-width:760px">Над окном — строка «Что проверить» для текущего экрана. «Простой / Расширенный» меняет, сколько техники видно: в Расширенном появляются «Система», имена инструментов, коды ошибок и id моделей. Тема по умолчанию следует за Lor или системой. ⌘K работает с любого экрана.</p>
      </div>
    </div>`;
  }

  // ---------- today ----------
  function today() {
    const s = S();
    const ev = D.events.map((e) => e.now ? `<div class="now-line">${e.now}</div>` : `<div class="event ${e.past ? "past" : ""}"><time>${e.t}</time><span>${esc(e.title)}${e.where ? ` <span class="muted">· ${esc(e.where)}</span>` : ""}</span>${e.person ? `<button class="btn sm" data-act="prep" data-go-after="person">${icon("sparkle").replace("<svg", '<svg width="12" height="12" style="stroke:currentColor;fill:none;stroke-width:1.5"')}Подготовиться</button>` : "<span></span>"}</div>`).join("");
    const tasks = D.tasks.map((t) => `<div class="row ${s.done.has(t.id) ? "done" : ""}"><input type="checkbox" class="check round" data-act="toggle-done" data-id="${t.id}" ${s.done.has(t.id) ? "checked" : ""} aria-label="Сделано: ${esc(t.title)}"><span class="title">${esc(t.title)}${t.fresh ? ' <span class="badge info">из чата</span>' : ""}</span><span class="meta"><span class="chip ctx">${t.ctx}</span>${t.due ? `<span class="chip due">${t.due}</span>` : ""}<span>${t.min}</span><button class="btn ghost sm" data-act="toast" data-msg="Напомню: сегодня в 16:00 · Изменить время в «Деле»" aria-label="Напомнить">${icon("bell").replace("<svg", '<svg width="14" height="14" style="stroke:currentColor;fill:none;stroke-width:1.5"')}<span class="s-only">Напомнить</span></button></span></div>`).join("");
    return `<div class="screen center">
      ${head("Сегодня", `${D.today} · 5 дел, 1 срок сегодня, во входящих ${D.inbox.length - Object.keys(s.resolved).length}`)}
      ${s.review ? "" : `<div class="review-card"><div><b>Итоги недели готовы</b><p>14 дел закрыто, 3 зависли больше недели, цель «Английский B2» отстаёт. Займёт 10 минут.</p></div><div class="btn-row"><button class="btn ghost sm" data-act="review-later">Завтра</button><button class="btn primary sm" data-act="toast" data-msg="Откроется мастер «Итоги недели» — 4 шага, по одному вопросу">Подвести итоги</button></div></div>`}
      <div class="section"><div class="section-head"><h2 class="t-section">Утренняя сводка</h2><span class="muted small">на 08:00</span></div>
        <p style="margin:0">Доброе утро! Сегодня 3 встречи и 1 срок. В 15:00 встреча с Иваном Петровым — он ищет дизайнера для сайта, я подготовил короткую сводку. Начните с плана отчёта для Анны: до встречи есть окно 13:30–14:45.</p></div>
      <div class="section"><div class="section-head"><h2 class="t-section">Календарь</h2><span class="muted small">5 событий · Google, iCloud</span></div><div class="events">${ev}</div></div>
      <div class="section"><div class="section-head"><h2 class="t-section">Дела на сегодня</h2><a href="#" data-act="toast" data-msg="«Все дела» — вкладка «Сегодня», а не отдельный пункт меню">Все дела →</a></div><div class="list">${tasks}</div></div>
      <div class="section"><div class="section-head"><h2 class="t-section">Напоминания</h2></div><div class="row"><span class="dot cloud"></span><span class="title">Написать Ивану про дизайнера</span><span class="meta">пн, 7 дек., 10:00</span></div></div>
      <div class="section"><div class="section-head"><h2 class="t-section">Ожидаю</h2></div><div class="row"><span class="dot warn"></span><span class="title">Олег — смета ремонта кухни</span><span class="meta">до 10 дек.</span></div></div>
    </div>`;
  }

  // ---------- inbox ----------
  function inbox() {
    const s = S();
    const cards = D.inbox.map((it) => {
      if (s.resolved[it.id]) return `<div class="card clarify"><div class="resolved-line"><span class="ok">${icon("check").replace("<svg", '<svg width="14" height="14" style="stroke:currentColor;fill:none;stroke-width:2"')} ${s.resolved[it.id]}</span><span class="muted">«${esc(it.raw.slice(0, 48))}${it.raw.length > 48 ? "…" : ""}»</span><span style="margin-left:auto" class="btn-row"><button class="link-btn" data-go="today">Открыть</button><button class="link-btn" data-act="unresolve" data-id="${it.id}">Отменить</button></span></div></div>`;
      const parts = it.parts.map((p) => `<div class="row"><span class="badge ${p[0] === "Дело" ? "info" : "outline"}">${p[0]}</span><span class="title">${esc(p[1])}</span><span class="meta">${p[2]}</span></div>`).join("");
      const n = it.parts.length;
      const msg = it.parts[0][0] === "Дело" ? `${n} ${n === 1 ? "дело добавлено" : "дела добавлены"}` : it.parts[0][0] === "Справка" ? "Сохранено в проект «Квартира»" : "Отложено в «Когда-нибудь»";
      return `<div class="card clarify"><div class="raw"><q>${esc(it.raw)}</q><div class="muted small" style="margin-top:4px">${it.src}</div></div>
        <div class="proposal"><div class="what small muted" style="margin-bottom:4px">Предлагаю${n > 1 ? ` разделить на ${n}` : ""}:</div>${parts}
        ${X(`<div class="detail">уверенность 0,86 · дата разобрана кодом из «${it.parts[0][2]}» · модель chatgpt/gpt-6-luna · инструмент inbox_process</div>`)}
        <div class="btn-row" style="margin-top:12px"><button class="btn primary sm" data-act="resolve" data-id="${it.id}" data-msg="${msg}">Принять ${kbd("⏎")}</button><button class="btn sm" data-act="toast" data-msg="Откроется правка: название, срок, проект">Изменить</button><button class="btn ghost sm" data-act="toast" data-msg="Вернётся завтра утром">Позже</button></div></div></div>`;
    }).join("");
    const caps = s.captures.map((c) => `<div class="row"><span class="dot cloud"></span><span class="title">${esc(c)}</span><span class="meta">только что · будет разобрано</span></div>`).join("");
    return `<div class="screen center">
      ${head("Входящие", "Всё, что вы записали: из окна, ⌥⇧Space, Telegram и чата. Помощник предлагает, куда это положить.", `<button class="btn" data-act="accept-all">Принять все</button>`)}
      <form class="capture" data-form="capture"><span class="muted">${icon("plus").replace("<svg", '<svg width="16" height="16" style="stroke:currentColor;fill:none;stroke-width:1.5"')}</span><input id="capture" placeholder="Записать мысль…  например: «позвонить маме в субботу»" aria-label="Записать мысль" autocomplete="off"><span class="hint">⏎ записать · везде: ⌥⇧Space</span></form>
      ${caps ? `<div class="list" style="margin:-12px 0 20px">${caps}</div>` : ""}
      <div class="stack">${cards}</div>
    </div>`;
  }

  // ---------- chat ----------
  const ITEMS = [
    { k: "Встреча", v: "Иван Петров, сегодня — «ищет дизайнера для сайта»", tool: "interaction_add", go: "person" },
    { k: "Факт", v: "«Иван Петров ищет дизайнера для сайта студии „Линия“»", tool: "memory_remember", go: "memory" },
    { k: "Напоминание", v: "пн, 7 дек., 10:00 — «написать Ивану»", tool: "reminder_add", go: "today" },
    { k: "Дело", v: "«Найти портфолио дизайнеров для Ивана» · проект «Сайт студии»", tool: "task_add", go: "today" },
  ];
  const BATCH = [
    { title: "Изменить ячейку B14 в budget.xlsx", sub: "Отчёт Q4 · Итого: 1 180 000 → 1 240 000", grp: "C", tool: "office_edit", args: '{ "path": "Отчёт Q4/budget.xlsx", "ops": [{ "set": "Лист1!B14", "value": 1240000 }] }', diff: true },
    { title: "Изменить дату в «Письмо Анне.docx»", sub: "Отчёт Q4 · «до 10 декабря» → «до 12 декабря»", grp: "C", tool: "office_edit", args: '{ "path": "Отчёт Q4/Письмо Анне.docx", "ops": [{ "replace": "до 10 декабря", "with": "до 12 декабря" }] }' },
    { title: "Запустить команду «выгрузка отчёта»", sub: "scripts/export.sh → Отчёт Q4/out/", grp: "D", tool: "shell_run", args: '{ "cmd": "bash scripts/export.sh --out out/" }', why: "Команда может менять файлы и ходить в сеть — поэтому спрашиваю" },
  ];
  LH.ITEMS = ITEMS; LH.BATCH = BATCH;
  function doneLine() {
    const s = S();
    const off = s.t1off;
    const all = off.size === ITEMS.length;
    const items = ITEMS.map((it, i) => `<div class="di ${off.has(i) ? "off" : ""}"><span class="k">${it.k}</span><span class="v">${esc(it.v)}</span>${X(`<span class="mono muted">${it.tool}</span>`)}${off.has(i) ? '<span class="muted small">отменено</span>' : `<button class="link-btn small" data-act="undo-item" data-i="${i}">Отменить</button>`}</div>`).join("");
    return `<div class="done-line ${all ? "undone" : ""}"><span class="lead">${icon("check").replace("<svg", '<svg width="14" height="14" style="stroke:currentColor;fill:none;stroke-width:2;vertical-align:-2px"')} ${all ? "Всё отменено" : `Сделано: ${ITEMS.length - off.size} из ${ITEMS.length}`}</span><span class="muted">${all ? "ничего не записано" : "без вопросов — это ваши данные, всё можно отменить"}</span><span class="push">${all ? `<button class="link-btn" data-act="redo-all">Вернуть</button>` : `<button class="btn sm" data-act="undo-all">${icon("undo").replace("<svg", '<svg width="12" height="12" style="stroke:currentColor;fill:none;stroke-width:1.5"')}Отменить всё</button>`}</span><div class="done-items">${items}</div></div>`;
  }
  function batchCard() {
    const s = S();
    const on = BATCH.map((_, i) => !s.bOff.has(i));
    const n = on.filter(Boolean).length;
    if (s.batch !== "pending") {
      const ok = s.batch === "done";
      return `<div class="batch done"><div class="batch-head"><span>${ok ? `Разрешено: ${s.bDoneN} из 3` : "Отклонено"}</span><span class="x-only mono">ход 2 · ${ok ? "allow" : "deny"}</span></div><div class="batch-body">${ok ? `<div class="row-flex">${BATCH.map((b, i) => s.bDoneSet.has(i) ? `<span class="badge success">${esc(b.title.split(" в ")[0].split(" «")[0])}</span>` : "").join("")}</div><p class="muted small" style="margin:8px 0 0">Правки документов можно отменить: старые версии в истории файла. <button class="link-btn" data-act="undo-batch">Отменить правки</button></p>` : `<p class="muted" style="margin:0">Ничего не изменено. <button class="link-btn" data-act="batch-reset">Вернуть карточку</button></p>`}</div></div>`;
    }
    const rows = BATCH.map((b, i) => `<div class="batch-item ${on[i] ? "" : "off"}"><label><input type="checkbox" class="check" data-act="b-toggle" data-i="${i}" ${on[i] ? "checked" : ""}><span class="t">${esc(b.title)}<small>${esc(b.sub)}</small></span><span class="badge ${b.grp === "D" ? "warning" : "outline"}">${b.grp === "D" ? "вне Little Helper" : "в проекте"}</span><button class="btn ghost sm" data-act="b-open" data-i="${i}" aria-expanded="${s.bOpen.has(i)}">${s.bOpen.has(i) ? "Скрыть" : "Подробнее"}</button></label>
      ${s.bOpen.has(i) ? `<div class="more">${b.diff ? `<table class="diff"><thead><tr><th>Где</th><th>Было</th><th>Стало</th></tr></thead><tbody><tr><td>Лист1!B14 · Итого</td><td class="del">1 180 000</td><td class="add">1 240 000</td></tr></tbody></table>` : ""}${b.why ? `<div class="why">${icon("permissions").replace("<svg", '<svg width="12" height="12" style="stroke:currentColor;fill:none;stroke-width:1.5"')}${b.why}</div>` : ""}${X(`<pre class="code" style="margin-top:8px">${b.tool} ${esc(b.args)}\nправило: группа ${b.grp} · ${b.grp === "D" ? "спрашивать всегда" : "один вопрос на ход"}\nCLI: lh ${b.tool === "shell_run" ? "run" : "office apply"} …</pre>`)}</div>` : ""}</div>`).join("");
    return `<div class="batch" id="batch"><div class="batch-head"><span>Нужно ваше решение · одна карточка на ход</span><span class="x-only mono">3 вызова · группы C, D</span></div><div class="batch-body">
      <h4>Изменить 2 файла и запустить 1 команду</h4><div class="muted">Проект «Отчёт Q4». Снимите галочку с того, что делать не нужно.</div>
      ${rows}
      <div class="batch-actions"><button class="btn primary" data-act="b-allow" ${n ? "" : "disabled"}>${n === 3 ? "Разрешить все (3)" : `Разрешить выбранные (${n})`} ${kbd("⌘⏎")}</button><button class="btn" data-act="b-allow" data-scope="project" ${n ? "" : "disabled"}>Разрешать в этом проекте</button><button class="btn ghost" data-act="b-deny">Отклонить ${kbd("Esc")}</button></div>
      <div class="why">«Разрешать в этом проекте» не касается команд: они спрашивают всегда.</div>
    </div></div>`;
  }
  const projTitle = (id) => (id ? (D.projects.find((p) => p.id === id) || {}).title : "Без проекта");
  LH.projTitle = projTitle;
  const sm = (n, sz = 12) => icon(n).replace("<svg", `<svg width="${sz}" height="${sz}" style="stroke:currentColor;fill:none;stroke-width:1.5"`);
  const modelName = (m) => (m.startsWith("qwen") ? "На этом Mac" : m.startsWith("kimi") ? "Kimi · облако" : "ChatGPT · облако");
  const modelDot = (m) => (m.startsWith("qwen") ? "local" : "cloud");
  // «…» menu of a conversation: rename · move · pin · archive · delete. The only place for these actions (Simple stays minimal).
  function threadMenu(t) {
    const s = S();
    if (s.tMenu !== t.id) return "";
    if (s.tMove === t.id) return `<div class="menu" role="menu"><div class="caption muted" style="padding:4px 12px">Переместить в проект</div>${[...D.projects.map((p) => p.id), null].map((pid) => `<button role="menuitemradio" aria-checked="${t.project === pid}" data-act="t-move" data-id="${t.id}" data-p="${pid || ""}">${esc(projTitle(pid))}${t.project === pid ? "<small>сейчас</small>" : ""}</button>`).join("")}</div>`;
    if (t.archived) return `<div class="menu" role="menu"><button role="menuitem" data-act="t-unarchive" data-id="${t.id}">Вернуть из архива</button><hr><button role="menuitem" class="danger" data-act="t-delete" data-id="${t.id}">Удалить<small>можно отменить</small></button></div>`;
    return `<div class="menu" role="menu"><button role="menuitem" data-act="t-rename" data-id="${t.id}">Переименовать</button><button role="menuitem" data-act="t-move-open" data-id="${t.id}">Переместить в проект…<small>${esc(projTitle(t.project))}</small></button><button role="menuitem" data-act="t-pin" data-id="${t.id}">${t.pinned ? "Открепить" : "Закрепить"}</button><button role="menuitem" data-act="t-archive" data-id="${t.id}">В архив</button><hr><button role="menuitem" class="danger" data-act="t-delete" data-id="${t.id}">Удалить<small>можно отменить</small></button></div>`;
  }
  function threadItem(t, showProj) {
    const s = S();
    if (s.tRename === t.id) return `<div class="thread-row"><form data-form="rename" data-id="${t.id}" style="padding:2px"><input class="input" id="rename-input" value="${esc(t.title)}" aria-label="Новое название разговора" style="width:100%"></form></div>`;
    return `<div class="thread-row ${s.tMenu === t.id && !s.tMenuHead ? "menu-open" : ""}"><button class="thread-item" aria-current="${t.id === s.thread}" data-act="thread" data-id="${t.id}"><span class="tt">${t.pinned ? sm("pin", 11) + " " : ""}${esc(t.title)}</span><small>${showProj ? esc(projTitle(t.project)) + " · " : ""}${t.when}<span class="x-only"> · ${t.model}</span></small></button><button class="icon-btn tmore" data-act="t-menu" data-id="${t.id}" aria-label="Действия с разговором «${esc(t.title)}»" aria-expanded="${s.tMenu === t.id && !s.tMenuHead}">${icon("more")}</button>${s.tMenuHead ? "" : threadMenu(t)}</div>`;
  }
  function threadList() {
    const s = S();
    const q = s.chatQ.trim();
    let list = s.threads.filter((t) => !!t.archived === s.showArchive);
    if (s.chatFilter !== "all") list = list.filter((t) => (t.project || "none") === s.chatFilter);
    if (q) list = list.filter((t) => LH.matchWords(q, `${t.title} ${t.sub} ${t.text || ""} ${projTitle(t.project)}`));
    const archN = s.threads.filter((t) => t.archived).length;
    let body;
    if (!list.length) body = `<p class="muted small" style="padding:8px">${q ? `По «${esc(q)}» разговоров нет. Ищу в названиях и тексте.` : s.showArchive ? "Архив пуст." : "Здесь пока нет разговоров."}</p>`;
    else if (s.showArchive || q) body = list.map((t) => threadItem(t, true)).join("");
    else {
      const pinned = list.filter((t) => t.pinned);
      const groups = [...D.projects.map((p) => p.id), null].map((pid) => [pid, list.filter((t) => !t.pinned && t.project === pid)]).filter(([, l]) => l.length);
      body = (pinned.length ? `<div class="tgroup"><div class="tg-head"><span>Закреплённые</span></div>${pinned.map((t) => threadItem(t, true)).join("")}</div>` : "") +
        groups.map(([pid, l]) => `<div class="tgroup"><div class="tg-head"><span>${esc(projTitle(pid))}</span><button class="icon-btn tg-add" data-act="new-chat" data-p="${pid || ""}" aria-label="Новый чат: ${esc(projTitle(pid))}" title="Новый чат: ${esc(projTitle(pid))}">${sm("plus", 12)}</button></div>${l.map((t) => threadItem(t, false)).join("")}</div>`).join("");
    }
    const filter = `<select class="input x-only" style="width:100%;margin-bottom:8px" data-change="chat-filter" aria-label="Фильтр по проекту"><option value="all" ${s.chatFilter === "all" ? "selected" : ""}>Все проекты</option>${D.projects.map((p) => `<option value="${p.id}" ${s.chatFilter === p.id ? "selected" : ""}>${esc(p.title)}</option>`).join("")}<option value="none" ${s.chatFilter === "none" ? "selected" : ""}>Без проекта</option></select>`;
    return `<aside class="threads" aria-label="Разговоры">
      <button class="btn primary sm" style="width:100%;margin-bottom:8px" data-act="new-chat">${sm("plus")}Новый чат ${kbd("⌘N")}</button>
      <form data-form="chat-q"><input class="input" id="chat-q" value="${esc(s.chatQ)}" placeholder="Найти в разговорах…" aria-label="Найти в разговорах" autocomplete="off"></form>
      ${filter}
      ${s.showArchive ? `<div class="tg-head"><button class="link-btn small" data-act="archive-view">${sm("back", 11)} Все разговоры</button><span>Архив</span></div>` : ""}
      ${body}
      ${s.showArchive ? "" : `<button class="link-btn small" style="margin:12px 8px 0" data-act="archive-view">Архив (${archN})</button>`}
    </aside>`;
  }
  function chat() {
    const s = S();
    const t = s.threads.find((x) => x.id === s.thread) || s.threads[0];
    const extra = s.chat.map((m) => m.role === "user" ? `<div class="msg user">${esc(m.text)}</div>` : `<div class="msg">${m.memo ? `<div class="memo-line">${icon("check").replace("<svg", '<svg width="12" height="12" style="stroke:currentColor;fill:none;stroke-width:2"')}<b>${m.memoOff ? "Отменено" : "Запомнил"}:</b> «${esc(m.memo)}» ${m.memoOff ? "" : `· <button class="link-btn small" data-go="memory">Открыть в Памяти</button> · <button class="link-btn small" data-act="memo-undo" data-i="${s.chat.indexOf(m)}">Отменить</button>`}</div>` : ""}${m.thinking ? '<div class="thinking"><span class="dot active"></span>Думаю…</div>' : `<p ${m.streaming ? 'id="stream-p"' : ""}>${esc(m.text)}${m.streaming ? '<span aria-hidden="true">▍</span>' : ""}</p>`}</div>`).join("");
    let conv;
    if (t.id === "t1") conv = `
      <div class="msg user">Встретил Ивана Петрова, он ищет дизайнера для сайта. Напомни в понедельник ему написать и добавь задачу «найти портфолио».</div>
      <div class="activity"><button data-act="toggle-steps" aria-expanded="${s.stepsOpen}"><span class="chev">›</span> Нашёл Ивана Петрова в памяти, записал 4 вещи</button>${s.stepsOpen ? `<div class="steps"><div class="step"><b>Искал в людях</b> «Иван» → Иван Петров ${X('<span class="mono">people_search</span>')}</div>${ITEMS.map((it) => `<div class="step"><b>${it.k}</b> ${esc(it.v)} ${X(`<span class="mono">${it.tool}</span>`)}</div>`).join("")}</div>` : ""}</div>
      ${doneLine()}
      <div class="msg"><p>Записал. В понедельник в 10:00 напомню написать Ивану. Дело «Найти портфолио» — в проекте «Сайт студии», без срока. Поставить на эту неделю?</p><div class="msg-meta"><span>Использованы факты (2)</span>${X("<span>chatgpt/gpt-6-luna · 1,9 с · 0,004 $</span>")}</div></div>
      <p class="muted small">Одна карточка на ход для правок файлов и команды — в разговоре <button class="link-btn" data-act="thread" data-id="t2">«Отчёт Q4 — бюджет»</button>.</p>${extra}`;
    else if (t.id === "t2") conv = `
      <div class="msg user">В budget.xlsx поставь итог 1 240 000, в письме Анне сдвинь срок на 12 декабря и запусти выгрузку.</div>
      <div class="activity"><button aria-expanded="false"><span class="chev">›</span> Прочитал budget.xlsx и «Письмо Анне.docx» — без вопросов, это чтение</button></div>
      ${batchCard()}
      ${s.batch === "done" ? '<div class="msg"><p>Готово: итог 1 240 000, срок в письме — 12 декабря. Выгрузка лежит в «Отчёт Q4/out/report-q4.pdf».</p></div>' : ""}${extra}`;
    else if (t.fresh) conv = extra || `<div class="empty-chat"><h2 class="t-title">Новый разговор${t.project ? ` в проекте «${esc(projTitle(t.project))}»` : ""}</h2><p class="muted">${t.project ? "Помощник видит файлы, дела и прошлые разговоры этого проекта." : "Без проекта: помощник видит вашу память, но не файлы проектов. Проект можно выбрать в шапке."}</p></div>`;
    else conv = `<div class="msg user">${esc(t.title)}</div><div class="msg"><p>${esc(t.sub)}.</p><p class="muted small">Прототип: подробно нарисованы «Встреча с Иваном» и «Отчёт Q4 — бюджет».</p></div>${extra}`;
    const projs = [...D.projects.map((p) => p.id), null];
    const header = `<div class="chat-head"><b class="ch-title">${esc(t.title)}</b>${t.archived ? '<span class="badge outline">в архиве</span>' : ""}
      <div class="ch-proj"><button class="proj-chip" data-act="proj-pick" aria-expanded="${s.projPick}" aria-haspopup="menu" title="Проект разговора: от него зависят файлы и разрешения">${sm(t.project ? "projects" : "chat")}${esc(projTitle(t.project))}<span aria-hidden="true">▾</span></button>
      ${s.projPick ? `<div class="menu" role="menu" style="left:0;right:auto"><div class="caption muted" style="padding:4px 12px">Проект разговора</div>${projs.map((pid) => `<button role="menuitemradio" aria-checked="${t.project === pid}" data-act="t-move" data-id="${t.id}" data-p="${pid || ""}">${esc(projTitle(pid))}${t.project === pid ? "<small>сейчас</small>" : ""}</button>`).join("")}</div>` : ""}</div>
      <span class="x-only mono muted small">${t.model}</span><span class="push"></span>
      <button class="btn sm" data-act="new-chat" data-p="${t.project || ""}" title="Новый чат в том же проекте">${sm("plus")}Новый чат</button>
      <div class="thread-row head-more"><button class="icon-btn" data-act="t-menu" data-id="${t.id}" data-where="head" aria-label="Действия с разговором" aria-expanded="${s.tMenu === t.id && s.tMenuHead}">${icon("more")}</button>${s.tMenuHead ? threadMenu(t) : ""}</div></div>`;
    return `<div class="chat2">${threadList()}
      <div class="chat chat-v2">${header}<div class="thread" id="thread"><div class="thread-in">${conv}</div></div>
      <div class="composer-wrap">
        ${s.chat.length || !(t.id === "t1" || t.fresh) ? "" : `<div class="suggests"><button class="btn sm" data-act="suggest" data-q="Запомни: по пятницам я работаю из дома">Запомни: по пятницам я работаю из дома</button><button class="btn sm" data-act="suggest" data-q="Что мне обсудить с Иваном?">Что мне обсудить с Иваном?</button></div>`}
        <div class="composer"><textarea id="composer" rows="2" placeholder="Спросите или поручите…  / — команды, @ — человек, проект или файл" aria-label="Сообщение">${esc(s.draft)}</textarea>
        <div class="composer-bar"><button class="model-chip" data-act="toast" data-msg="Выбор модели: ChatGPT (облако) · на этом Mac"><span class="dot ${modelDot(t.model)}"></span><span class="s-only">${modelName(t.model)}</span><span class="x-only mono">${t.model}</span></button><span class="push"></span>${s.streaming ? `<button class="icon-btn" data-act="stop" aria-label="Остановить">${icon("stop")}</button>` : `<button class="btn primary sm" data-act="send">Отправить ${kbd("⏎")}</button>`}</div></div></div></div></div>`;
  }

  // ---------- projects / project page / goals ----------
  const plural = (n, a, b, c) => (n % 10 === 1 && n % 100 !== 11 ? a : n % 10 >= 2 && n % 10 <= 4 && (n % 100 < 10 || n % 100 >= 20) ? b : c);
  function projects() {
    const s = S();
    const cards = D.projects.map((p) => {
      const n = s.threads.filter((t) => t.project === p.id && !t.archived).length;
      return `<div class="card goal-card"><div class="between"><h3><a href="#" data-act="open-project" data-id="${p.id}" style="color:inherit">${esc(p.title)}</a></h3>${p.files ? `<button class="btn ghost sm" data-act="toast" data-msg="Откроется папка в Finder — положите туда файлы, я их прочитаю">Открыть в Finder</button>` : '<span class="badge outline">без папки</span>'}</div><p class="muted" style="margin:0">${esc(p.desc)}</p>
      <div class="row-flex small muted"><span>${p.files} файлов</span><span>· ${p.tasks} дела</span><span>· ${n} ${plural(n, "разговор", "разговора", "разговоров")}</span><span class="s-only">· ${p.files ? (p.saved ? '<span style="color:var(--status-success-fg)">изменения сохранены</span>' : '<span style="color:var(--status-warning-fg)">есть несохранённые изменения</span>') : "многошаговое дело"}</span></div>
      ${X(`<div class="mono muted">git: ${esc(p.git)}</div>`)}
      <div class="btn-row"><button class="btn sm" data-act="open-project" data-id="${p.id}">Открыть</button><button class="btn ghost sm" data-act="new-chat" data-p="${p.id}">${sm("plus")}Новый чат</button></div></div>`;
    }).join("");
    return `<div class="screen wide">${head("Проекты", "Одно понятие: у проекта может быть папка, а может и не быть. Разговоры живут в проектах.", `<button class="btn primary" data-act="toast" data-msg="Новый проект: шаблон «Документы», «Код», «Пустой»">Новый проект</button>`)}<div class="grid2">${cards}</div></div>`;
  }
  function project() {
    const s = S();
    const p = D.projects.find((x) => x.id === s.projId) || D.projects[0];
    const tab = s.projTab;
    const threads = s.threads.filter((t) => t.project === p.id && !t.archived).sort((a, b) => (b.pinned ? 1 : 0) - (a.pinned ? 1 : 0));
    const tabs = [["chats", `Разговоры <span class="muted num">${threads.length}</span>`], ["about", "О проекте"], ["tasks", `Дела <span class="muted num">${p.tasks}</span>`], ["files", `Файлы <span class="muted num">${p.files}</span>`]];
    let body;
    if (tab === "chats") body = threads.length ? `<div class="table-wrap" style="overflow:visible"><table class="data"><thead><tr><th>Разговор</th><th>Последнее сообщение</th><th>Модель</th><th class="r"><span class="sr-only">Действия</span></th></tr></thead><tbody>${threads.map((t) => `<tr class="click" data-act="thread" data-id="${t.id}"><td class="wrap"><b style="font-weight:500">${t.pinned ? sm("pin", 11) + " " : ""}${esc(t.title)}</b><div class="muted small">${esc(t.sub)}</div></td><td>${t.when}</td><td><span class="privacy"><span class="dot ${modelDot(t.model)}"></span><span class="s-only">${modelName(t.model)}</span><span class="x-only mono">${t.model}</span></span></td><td class="r"><div class="thread-row" style="display:inline-block"><button class="icon-btn" data-act="t-menu" data-id="${t.id}" aria-label="Действия с разговором «${esc(t.title)}»" aria-expanded="${s.tMenu === t.id}">${icon("more")}</button>${s.tMenuHead ? "" : threadMenu(t)}</div></td></tr>`).join("")}</tbody></table></div>`
      : `<div class="state"><h3>В проекте пока нет разговоров</h3><p>Новый чат отсюда сразу попадёт в «${esc(p.title)}»: помощник будет видеть его файлы и дела.</p><div class="btn-row"><button class="btn primary" data-act="new-chat" data-p="${p.id}">Новый чат</button></div></div>`;
    else if (tab === "about") body = `<p style="margin-top:0">${esc(p.desc)}</p><dl class="kv"><dt>Желаемый результат</dt><dd>${p.id === "p1" ? "Сайт студии запущен до 1 февраля" : p.id === "p2" ? "Отчёт Q4 сдан Анне до 15 декабря" : "Кухня готова, счета закрыты"}</dd><dt>Сохранение</dt><dd>${p.files ? (p.saved ? "изменения сохранены · резервная копия: GitHub" : "есть несохранённые изменения") : "папки нет"}</dd></dl>${X(`<p class="mono muted">git: ${esc(p.git)}</p>`)}`;
    else body = `<p class="muted">В прототипе эта вкладка не нарисована.</p>`;
    return `<div class="screen wide"><button class="btn ghost sm" data-go="projects" style="margin-bottom:12px">${sm("back")}Проекты</button>
      ${head(esc(p.title), esc(p.desc), `<button class="btn primary" data-act="new-chat" data-p="${p.id}">${sm("plus")}Новый чат ${kbd("⌘N")}</button>${p.files ? '<button class="btn" data-act="toast" data-msg="Откроется папка в Finder">Открыть в Finder</button>' : ""}`)}
      <div class="tabs" role="tablist">${tabs.map(([id, n]) => `<button role="tab" aria-selected="${tab === id}" data-act="proj-tab" data-tab="${id}">${n}</button>`).join("")}</div>${body}</div>`;
  }
  function goals() {
    const cards = D.goals.map((g) => `<div class="card goal-card"><div class="between"><h3>${esc(g.title)}</h3><span class="badge ${g.status === "Отстаёт" ? "warning" : "success"}">${g.status}</span></div><div class="progress ${g.status === "Отстаёт" ? "warn" : ""}"><i style="width:${g.pct}%"></i></div><div class="between small muted"><span>${g.pct}% · план ${g.plan}%</span><span>${esc(g.next)}</span></div></div>`).join("");
    return `<div class="screen center">${head("Цели", "Без изменений с v1 — только место в навигации.", `<button class="btn primary" data-act="toast" data-msg="Новая цель: «Хочу научиться…», «Хочу закончить к дате…» — фреймворк выберет помощник">Новая цель</button>`)}<div class="stack">${cards}</div></div>`;
  }

  // ---------- memory ----------
  function memory() {
    const s = S();
    const tab = s.memTab;
    const tabs = [["facts", `Факты <span class="muted num">${D.facts.length}</span>`], ["people", `Люди <span class="muted num">${D.people.length}</span>`], ["suggested", `Предложено запомнить <span class="muted num">${D.suggested.filter((x) => !s.memResolved[x.id]).length}</span>`]];
    let body = "";
    if (tab === "facts") {
      body = `<input class="input search" placeholder="Найти факт…" aria-label="Найти факт" style="margin-bottom:8px">` + D.facts.map((f) => {
        const off = s.forgotten.has(f.id);
        const editing = s.editFact === f.id;
        return `<div class="fact ${off ? "off" : ""}"><div class="t">${editing ? `<input class="input" style="width:100%" value="${esc(f.text)}" aria-label="Новый текст факта"><small>Старая версия сохранится в истории. В следующих ответах я буду использовать новую.</small><div class="btn-row" style="margin-top:8px"><button class="btn primary sm" data-act="fact-save" data-id="${f.id}">Сохранить</button><button class="btn ghost sm" data-act="fact-edit" data-id="">Отмена</button></div>` : `<span>${esc(f.text)}${s.pinned.has(f.id) || f.pinned ? ' <span class="badge outline">закреплён</span>' : ""}</span><small>${esc(f.src)}${off ? " · больше не учитывается" : ""}${X(` · id f-${f.id}0${f.id} · conf 0,9`)}</small>`}</div>
          ${editing ? "" : off ? `<button class="btn sm" data-act="fact-restore" data-id="${f.id}">Снова учитывать</button>` : `<button class="btn sm" data-act="fact-edit" data-id="${f.id}">Исправить</button><button class="icon-btn" data-act="fact-menu" data-id="${f.id}" aria-label="Ещё" aria-expanded="${s.factMenu === f.id}">${icon("more")}</button>`}
          ${s.factMenu === f.id ? `<div class="menu" role="menu"><button data-act="pin" data-id="${f.id}">Закрепить<small>всегда в контексте</small></button><button data-act="toast" data-msg="Факт будет виден только моделям на этом Mac">Только для моделей на этом Mac</button><button data-act="toast" data-msg="История: 2 версии · 12 ноя., 2 дек.">История изменений</button><hr><button data-act="forget" data-id="${f.id}">Больше не учитывать<small>можно вернуть</small></button><button class="danger" data-act="erase" data-id="${f.id}">Удалить навсегда…</button></div>` : ""}</div>`;
      }).join("");
    } else if (tab === "people") {
      body = `<div class="callout row-flex" style="margin-bottom:12px"><span>1 предложение: «Иван Петров — встреча 4 дек.» из чата</span><button class="link-btn" style="margin-left:auto" data-act="toast" data-msg="Откроется проверка: кто, когда, что запомнить">Посмотреть</button></div>
        <div class="list people-list">${D.people.map((p) => `<div class="row" data-go="${p.id === "ivan" ? "person" : "memory"}" ${p.id === "ivan" ? "" : 'data-act="toast" data-msg="В прототипе открыта только карточка Ивана Петрова"'}><span class="avatar">${initials(p.name)}</span><span class="title"><b style="font-weight:500">${esc(p.name)}</b> <span class="muted">· ${esc(p.role)}</span></span><span class="meta">${p.meet ? `<span class="chip date">${p.meet}</span>` : ""}${p.wait ? `<span class="chip due">ждёте: ${p.wait}</span>` : ""}<span>последний разговор ${p.last}</span></span></div>`).join("")}</div>`;
    } else {
      body = D.suggested.map((x) => `<div class="fact"><div class="t"><span>${esc(x.text)}</span><small>${esc(x.src)} · найдено автоматически, без вашего «запомни»</small></div>${s.memResolved[x.id] ? `<span class="muted">${s.memResolved[x.id]}</span>` : `<button class="btn primary sm" data-act="mem-yes" data-id="${x.id}">Запомнить</button><button class="btn ghost sm" data-act="mem-no" data-id="${x.id}">Не нужно</button>`}</div>`).join("") + `<p class="muted small" style="margin-top:12px">Сюда попадает только то, что помощник заметил сам. Сказанное «запомни» сохраняется сразу — со строкой «Запомнил · Отменить» в чате.</p>`;
    }
    return `<div class="screen center">${head("Память", "Что помощник знает о вас и о людях вокруг. Используется в ответах; всё можно исправить.")}
      <div class="tabs" role="tablist">${tabs.map(([id, t]) => `<button role="tab" aria-selected="${tab === id}" data-act="mem-tab" data-tab="${id}">${t}</button>`).join("")}</div>${body}</div>`;
  }

  // ---------- person ----------
  function person() {
    const s = S();
    const prep = s.prep ? `<div class="prep"><div class="prep-head"><span>${icon("sparkle").replace("<svg", '<svg width="14" height="14" style="stroke:currentColor;fill:none;stroke-width:1.5;vertical-align:-2px"')} К встрече сегодня в 15:00</span><button class="icon-btn" data-act="prep-close" aria-label="Скрыть">${icon("close")}</button></div><div class="prep-body">
      <div><h4>Что известно</h4><ul><li>Ищет дизайнера для сайта студии «Линия» <span class="src">· чат, сегодня</span></li><li>Бюджет сайта — до 400 тыс. ₽ <span class="src">· <a href="#" data-go="projects">Бриф сайта — Иван.docx</a>, стр. 2</span></li><li>Предпочитает созвоны по утрам <span class="src">· предложено, не подтверждено</span></li></ul></div>
      <div><h4>Чего ждём</h4><ul><li>Вы: портфолио 2–3 дизайнеров <span class="src">· дело без срока</span></li><li>Иван: тексты для главной страницы <span class="src">· обещал 28 ноя.</span></li></ul></div>
      <div><h4>Последние разговоры</h4><ul><li>Сегодня — встреча: «ищет дизайнера» <span class="src">· <a href="#" data-go="chat">чат</a></span></li><li>28 ноя. — «Как ответить Ивану про сроки» <span class="src">· чат</span></li></ul></div>
      <div><h4>Что можно обсудить</h4><ul><li>Сроки запуска до февраля и кто пишет тексты</li><li>Показать двух дизайнеров из портфолио</li></ul></div>
      <div class="btn-row"><button class="btn sm" data-go="chat">Продолжить в чате</button><button class="btn ghost sm" data-act="toast" data-msg="Сводка скопирована">Скопировать</button>${X('<span class="mono muted">people_search · person_show · files_search — 0,8 с</span>')}</div></div></div>` : "";
    return `<div class="screen wide"><button class="btn ghost sm" data-go="memory" style="margin-bottom:12px">${icon("back").replace("<svg", '<svg width="12" height="12" style="stroke:currentColor;fill:none;stroke-width:1.5"')}Память · Люди</button>
      <div class="screen-head"><div class="row-flex" style="gap:16px"><span class="avatar lg">ИП</span><div><h1 class="t-display">Иван Петров</h1><p class="lead">Дизайн-студия «Линия» · встреча сегодня в 15:00 ${X('<span class="mono">· p-ivan · alias: Ваня, I. Petrov</span>')}</p></div></div>
      <div class="btn-row"><button class="btn primary" data-act="prep">${s.prep ? "Сводка открыта" : "Подготовиться к встрече"}</button><button class="btn" data-act="toast" data-msg="Откроется форма: когда, о чём, что запомнить">+ Записать встречу или разговор</button><button class="icon-btn" aria-label="Ещё" data-act="toast" data-msg="Ещё: Изменить имя · Объединить с… · Удалить навсегда…">${icon("more")}</button></div></div>
      <div class="person-grid"><div>${prep}
        <div class="section" style="margin-top:0"><div class="section-head"><h2 class="t-section">Что известно</h2><button class="link-btn small" data-act="toast" data-msg="Добавить факт: «Иван …»">+ Факт</button></div>
          <div class="fact"><div class="t"><span>Ищет дизайнера для сайта студии «Линия»</span><small>из чата, сегодня 13:12</small></div><button class="btn ghost sm" data-go="memory">Исправить</button></div>
          <div class="fact"><div class="t"><span>Двое детей, сын учится в 5 классе</span><small>из чата, 10 окт.</small></div><button class="btn ghost sm" data-go="memory">Исправить</button></div>
          <div class="fact"><div class="t"><span>Почта: ivan@liniya.example</span><small>из визитки, 2 окт.</small></div><button class="btn ghost sm" data-go="memory">Исправить</button></div></div>
        <div class="section"><div class="section-head"><h2 class="t-section">Встречи и разговоры</h2></div><ul class="timeline"><li><time>сегодня, 15:00</time><span>Встреча: сайт студии <span class="badge info">скоро</span></span></li><li><time>сегодня, 13:12</time><span>Встретились — «ищет дизайнера» <span class="muted">· из чата</span></span></li><li><time>28 ноя.</time><span>Обсуждали сроки сайта <span class="muted">· Telegram</span></span></li><li><time>2 окт.</time><span>Познакомились на конференции</span></li></ul></div>
        <div class="section"><div class="section-head"><h2 class="t-section">Чего ждём</h2></div><div class="row"><span class="dot warn"></span><span class="title">Иван → тексты для главной</span><span class="meta">обещал 28 ноя.</span></div><div class="row"><input type="checkbox" class="check round" aria-label="Сделано"><span class="title">Найти портфолио дизайнеров для Ивана</span><span class="meta">дело · без срока</span></div></div>
      </div>
      <aside class="side-box"><h3>Упоминается в</h3>
        <div class="bl">${icon("chat")}<a href="#" data-go="chat">Встреча с Иваном</a><span class="muted small">сегодня</span></div>
        <div class="bl">${icon("chat")}<a href="#" data-go="chat">Как ответить Ивану про сроки</a></div>
        <div class="bl">${icon("projects")}<a href="#" data-go="projects">Сайт студии</a><span class="muted small">проект</span></div>
        <div class="bl">${icon("doc")}<a href="#" data-go="projects">Бриф сайта — Иван.docx</a></div>
        <div class="bl">${icon("cal")}<span>Календарь: 2 встречи</span></div>
        <div class="bl">${icon("inbox")}<span>Входящие: «курс по фигме, который советовал Иван»</span></div>
      </aside></div></div>`;
  }

  // ---------- search (full results) ----------
  LH.matchWords = function (q, text) {
    // prefix of any word; no fuzzy subsequence (H5)
    if (!q) return true;
    const norm = (x) => x.toLowerCase().replace(/ё/g, "е");
    const words = norm(text).split(/[\s«»"“„.,:;!?()—\-/]+/);
    const qs = norm(q).split(/\s+/).filter(Boolean);
    return qs.every((w) => words.some((t) => t.startsWith(w)));
  };
  LH.hl = function (q, text) {
    let out = esc(text);
    if (!q) return out;
    q.split(/\s+/).filter(Boolean).forEach((w) => {
      const re = new RegExp(`(^|[\\s«"„(—-])(${w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&").replace(/е/gi, "[её]")})`, "gi");
      out = out.replace(re, "$1<mark>$2</mark>");
    });
    return out;
  };
  function search() {
    const s = S();
    const q = s.searchQ;
    const res = LH.index.filter((r) => LH.matchWords(q, r.title + " " + r.sub));
    const f = s.searchType;
    const counts = Object.fromEntries(LH.types.map(([t]) => [t, res.filter((r) => r.type === t).length]));
    const chips = `<div class="seg" role="group" aria-label="Тип"><button aria-pressed="${f === "all"}" data-act="s-type" data-t="all">Все ${res.length}</button>${LH.types.filter(([t]) => counts[t]).map(([t, n]) => `<button aria-pressed="${f === t}" data-act="s-type" data-t="${t}">${n} ${counts[t]}</button>`).join("")}</div>`;
    const groups = LH.types.filter(([t]) => (f === "all" || f === t) && counts[t]).map(([t, n]) => `<div class="section"><div class="section-head"><h2 class="t-section">${n}</h2><span class="muted small">${counts[t]}</span></div>${res.filter((r) => r.type === t).map((r) => `<button class="sres" data-go="${r.go}">${icon(r.icon)}<span>${LH.hl(q, r.title)}<small>${LH.hl(q, r.sub)}</small></span><span class="muted small">${t === "people" ? "Открыть карточку" : ""}</span></button>`).join("")}</div>`).join("");
    return `<div class="screen center">${head("Поиск", "Один поиск по всему: люди, факты, разговоры, дела, цели и документы. Отсюда же — в ⌘K.")}
      <form class="capture" data-form="search"><span class="muted">${icon("search").replace("<svg", '<svg width="16" height="16" style="stroke:currentColor;fill:none;stroke-width:1.5"')}</span><input id="search-q" value="${esc(q)}" placeholder="Имя, слово, файл…" aria-label="Поиск" autocomplete="off"><span class="hint">ищет по началу слов · можно в английской раскладке</span></form>
      ${res.length ? chips + groups : `<div class="state"><h3>По «${esc(q)}» ничего не нашёл</h3><p>Проверьте раскладку или начните слово иначе. Можно записать это как мысль или спросить помощника — он поищет и в документах целиком.</p><div class="btn-row"><button class="btn" data-act="capture-q">Записать: «${esc(q)}»</button><button class="btn primary" data-act="ask-q">Спросить помощника</button></div></div>`}
    </div>`;
  }

  // ---------- system (Extended) ----------
  function system() {
    const s = S();
    const tabs = [["log", "Журнал работы"], ["models", "Модели и расход"], ["perm", "Разрешения"], ["skills", "Навыки и подключения"], ["mcp", "Доступ других ассистентов"], ["memdebug", "Поиск по памяти: отладка"]];
    const t = s.sysTab;
    const tbl = (h, rows) => `<div class="table-wrap"><table class="data"><thead><tr>${h.map((x) => `<th>${x}</th>`).join("")}</tr></thead><tbody>${rows.map((r) => `<tr>${r.map((c) => `<td>${c}</td>`).join("")}</tr>`).join("")}</tbody></table></div>`;
    const body = {
      log: tbl(["Время", "Что", "Как", "Длит.", "Итог"], [["13:12", "Чат «Встреча с Иваном»", '<span class="mono">people_search, interaction_add, memory_remember, reminder_add, task_add</span>', "3,1 с", '<span class="badge success">сделано, без вопросов</span>'], ["12:40", "Чат «Отчёт Q4»", '<span class="mono">office_edit ×2, shell_run</span>', "8,4 с", '<span class="badge warning">1 карточка</span>'], ["08:00", "Утренняя сводка", '<span class="mono">calendar_events, tasks_now</span>', "4,0 с", '<span class="badge success">ок</span>'], ["03:00", "Резервная копия", "git push", "2,2 с", '<span class="badge success">ок</span>']]),
      models: tbl(["Модель", "Где", "Вход", "Сегодня"], [["ChatGPT · gpt-6-luna", '<span class="privacy"><span class="dot cloud"></span>облако</span>', "вход ChatGPT", "0,41 $"], ["OpenRouter · kimi-k3", '<span class="privacy"><span class="dot cloud"></span>облако</span>', "ключ •••• 7f3a", "0,02 $"], ["qwen3.5:4b", '<span class="privacy"><span class="dot local"></span>на этом Mac</span>', "Ollama", "—"]]),
      perm: `<p class="muted" style="margin-top:0">Уровень по умолчанию — «Обычный». Меняется в Настройках → Разрешения.</p>` + tbl(["Группа", "Что", "Сейчас"], [["A. Свои списки", "дела, напоминания, входящие, отметки целей, встречи", "Сделано · Отменить"], ["B. Память", "«запомни» и «забудь», сказанные явно", "Сделано · Отменить"], ["C. Файлы в проекте", "правки документов и файлов внутри папки проекта", "одна карточка на ход"], ["D. Внешнее и настройки", "команды, внешние серверы, файлы вне проектов, настройки", "спрашивать всегда"]]),
      skills: tbl(["Навык или подключение", "Тип", "Состояние"], [["weekly-review-coach", "навык", '<span class="badge success">включён</span>'], ["goal-frameworks-coach", "навык", '<span class="badge success">включён</span>'], ["GitHub", "внешний сервер", '<span class="badge warning">нет ключа · Добавить</span>']]),
      mcp: `<p class="muted" style="margin-top:0">Claude, Cursor и Codex могут читать вашу память через Little Helper. Здесь видно, кто и что спрашивал.</p>` + tbl(["Когда", "Кто", "Что искал", "Отдано"], [["12:58", "Claude Desktop", "«стиль отчётов»", "2 факта"], ["вчера", "Cursor", "«Сайт студии»", "1 проект"]]),
      memdebug: `<input class="input search" value="Иван дизайнер" aria-label="Запрос" style="margin-bottom:12px">` + tbl(["#", "Факт", "Слова", "Сущности", "RRF"], [["1", "Иван Петров ищет дизайнера…", "0,82", "p-ivan", "0,031"], ["2", "Бюджет сайта — до 400 тыс.", "0,41", "p-ivan", "0,016"]]),
    }[t];
    return `<div class="screen wide">${head("Система", "Всё для тех, кто хочет видеть, как помощник работает. Вкладки — бывшие 6 пунктов «Расширенных».")}
      <div class="tabs" role="tablist">${tabs.map(([id, n]) => `<button role="tab" aria-selected="${t === id}" data-act="sys-tab" data-tab="${id}">${n}</button>`).join("")}</div>${body}</div>`;
  }

  // ---------- settings ----------
  function settings() {
    const s = S();
    const secs = [["general", "Основное"], ["account", "Аккаунт и модели"], ["keys", "Ключи и Telegram"], ["service", "Служба и обновления"], ["modules", "Модули"], ["perm", "Разрешения"]];
    const nav = secs.map(([id, n]) => `<button class="nav-item" data-act="set-sec" data-sec="${id}" ${s.setSec === id ? 'aria-current="page"' : ""}><span class="label">${n}</span>${id === "service" && s.svc === "outdated" ? '<span class="upd" title="Есть обновление"></span>' : ""}</button>`).join("");
    return `<div class="settings"><nav class="settings-nav" aria-label="Разделы настроек">${nav}</nav><div class="settings-body">${SET[s.setSec]()}</div></div>`;
  }
  const setting = (b, span, ctl) => `<div class="setting"><div class="txt"><b>${b}</b>${span ? `<span>${span}</span>` : ""}</div><div class="ctl">${ctl}</div></div>`;
  const SET = {
    general: () => `<h1 class="t-title" style="margin-bottom:12px">Основное</h1>
      ${setting("Режим интерфейса", "Расширенный показывает «Систему», имена инструментов и коды ошибок", `<div class="seg"><button data-act="set-mode" data-v="Простой" aria-pressed="${S().mode === "simple"}">Простой</button><button data-act="set-mode" data-v="Расширенный" aria-pressed="${S().mode === "extended"}">Расширенный</button></div>`)}
      ${setting("Быстрый ввод", "Окно поверх любых приложений", '<span class="kbd">⌥</span> <span class="kbd">⇧</span> <span class="kbd">Space</span>')}
      ${setting("Облачные модели", "Можно: вопросы уходят в ChatGPT. «Только на этом Mac» — всё остаётся здесь", '<div class="seg"><button aria-pressed="true">Можно</button><button aria-pressed="false" data-act="toast" data-msg="В прототипе не переключается">Только на этом Mac</button></div>')}
      ${setting("Настроить заново", "Пройти мастер первого запуска ещё раз — ничего не сломается", '<button class="btn" data-go="wizard">Открыть мастер</button>')}`,
    account: () => `<h1 class="t-title" style="margin-bottom:12px">Аккаунт и модели</h1>
      ${setting("ChatGPT", "Вы вошли: marina@example.com · подписка Plus", '<button class="btn" data-act="toast" data-msg="Выход из ChatGPT: ответы пойдут через ключ OpenRouter">Выйти</button>')}
      ${setting("Модель по умолчанию", '<span class="s-only">ChatGPT · облако</span><span class="x-only mono">chatgpt/gpt-6-luna · fast: openrouter/kimi-k3 · private: ollama/qwen3.5:4b</span>', '<button class="btn">Изменить</button>')}
      ${setting("Модель на этом Mac", "Ollama найдена · qwen3.5:4b — для приватных и фоновых задач", '<span class="badge success">работает</span>')}`,
    keys: () => keysTelegram(),
    service: () => serviceSettings(),
    modules: () => `<h1 class="t-title" style="margin-bottom:12px">Модули</h1>
      ${setting("Дела и входящие", "Утренняя сводка, «Сегодня», разбор мыслей", `<input type="checkbox" class="switch" checked aria-label="Дела и входящие">`)}
      ${setting("Цели", "Карточки целей, напоминания о прогрессе", `<input type="checkbox" class="switch" checked aria-label="Цели">`)}
      ${setting("Календарь", "Google и iCloud через Календарь macOS · 3 календаря", '<button class="btn">Выбрать календари</button>')}`,
    perm: () => `<h1 class="t-title" style="margin-bottom:4px">Разрешения</h1><p class="muted" style="margin:0 0 16px">Когда помощник спрашивает, а когда делает сам и сообщает «Сделано · Отменить».</p>
      <div class="levels">${[["Спрашивать обо всём", "Каждая запись — карточка. Как в v1."], ["Обычный", "Свои списки и память — сразу с «Отменить». Файлы — одна карточка на ход. Команды — всегда вопрос."], ["Доверять в проектах", "Как «Обычный», но правки файлов в проектах — тоже сразу с «Отменить»."]].map(([n, d], i) => `<button class="choice" aria-pressed="${S().permLevel === i}" data-act="perm-level" data-i="${i}"><span><b>${n}</b><span class="d">${d}</span></span></button>`).join("")}</div>
      <div class="section"><h2 class="t-section" style="margin-bottom:8px">По группам</h2>
      ${setting("A. Дела, напоминания, входящие, встречи", "обратимо, ваши данные", `<span class="badge success">сразу · Отменить</span>`)}
      ${setting("B. Память по «запомни» / «забудь»", "остальное — в «Предложено запомнить»", `<span class="badge success">сразу · Отменить</span>`)}
      ${setting("C. Файлы в папке проекта", "версии сохраняются, правку можно отменить", `<span class="badge info">${S().permLevel === 2 ? "сразу · Отменить" : S().permLevel === 0 ? "каждый раз" : "одна карточка на ход"}</span>`)}
      ${setting("D. Команды, внешние серверы, настройки", "побочные эффекты вне Little Helper", `<span class="badge warning">спрашивать всегда</span>`)}</div>`,
  };
  function keysTelegram() {
    const s = S();
    const k = s.keys;
    const keyRow = (id, ic, name, state, help) => {
      const set = k[id];
      return `<div class="key-row"><span class="ic">${ic}</span><div><b>${name}</b><small>${set ? `задан · •••• ${set} · хранится в связке ключей macOS` : help}</small></div><div class="btn-row">${set ? `<button class="btn sm" data-act="key-edit" data-id="${id}">Заменить</button><button class="btn ghost sm danger" data-act="key-del" data-id="${id}">Удалить</button>` : `<button class="btn sm" data-act="key-edit" data-id="${id}">Добавить ключ</button>`}</div>
        ${s.keyEdit === id ? `<div class="edit"><input class="input" id="key-input" type="password" placeholder="sk-…" aria-label="Ключ ${name}" autocomplete="off"><button class="btn primary sm" data-act="key-save" data-id="${id}">Сохранить</button><button class="btn ghost sm" data-act="key-edit" data-id="">Отмена</button><span class="muted small" style="flex-basis:100%">Ключ уйдёт службе и сохранится в связке ключей. ${s.kcSeen ? "" : "macOS может один раз спросить разрешение — нажмите «Разрешать всегда»."}</span></div>` : ""}</div>`;
    };
    const tg = s.tg;
    let tgBody;
    if (tg === "none") tgBody = `<div class="field"><label for="tg-token">Токен бота</label><div class="row-flex"><input class="input" id="tg-token" placeholder="123456789:AA…" style="flex:1" autocomplete="off"><button class="btn primary" data-act="tg-token">Сохранить</button></div><span class="help">Нет бота? В Telegram откройте <b>@BotFather</b> → <b>/newbot</b> → придумайте имя → скопируйте токен сюда. 2 минуты.</span></div>`;
    else if (tg === "pair") tgBody = `<div class="pair"><div class="qr">${qr("lh_marina_bot K7Q2-9F")}</div><div><b>Бот @lh_marina_bot готов. Привяжите телефон</b><ol><li>Наведите камеру телефона на код</li><li>Telegram откроет бота — нажмите <b>«Запустить»</b></li></ol><div class="code-box"><span>t.me/lh_marina_bot?start=K7Q2-9F</span><button class="btn ghost sm" data-act="toast" data-msg="Ссылка скопирована — откройте её на телефоне">Скопировать</button></div><p class="muted small" style="margin:8px 0">Код одноразовый, действует 10 минут. <span class="x-only">Как <span class="mono">lh telegram pair</span>, только без ручного /start.</span></p><div class="row-flex"><span class="thinking"><span class="dot active"></span>Жду нажатия «Запустить»…</span><button class="btn sm" data-act="tg-paired" style="margin-left:auto">Симулировать: телефон привязан</button></div></div></div>`;
    else tgBody = `<div class="setting"><div class="txt"><b>Привязан: @marina_s · iPhone</b><span>бот @lh_marina_bot · с 4 дек., 13:25</span></div><div class="ctl"><button class="btn ghost sm danger" data-act="tg-reset">Отвязать</button></div></div>
      ${setting("Вопрос без «?»", "Если сообщение похоже на вопрос, под «Записал во входящие» появится кнопка «Это вопрос — ответить»", '<input type="checkbox" class="switch" checked aria-label="Кнопка «Это вопрос»">')}
      ${setting("Разрешения в Telegram", "«Разрешать сегодня» вместо «в этой ветке»", '<span class="badge outline">как в приложении</span>')}
      <div class="section"><h2 class="t-section" style="margin-bottom:8px">Так бот поздоровается</h2><div class="tg-preview"><div class="bub">Привет! Я Little Helper. Пишите сюда мысли — я положу их во «Входящие». Вопрос начните с «?», например: <b>? что у меня завтра</b></div><div class="kb"><span>/inbox</span><span>/brief</span><span>/chat</span><span>/help</span></div><div class="bub me">купить батарейки до пятницы</div><div class="bub">Во «Входящих»: купить батарейки (срок: пт, 11 дек.)</div><div class="kb"><span>Разобрать сейчас</span><span>Отменить</span></div></div></div>`;
    return `<h1 class="t-title" style="margin-bottom:4px">Ключи и Telegram</h1><p class="muted" style="margin:0 0 8px">Всё, что раньше задавалось командами <span class="mono">lh secret set</span> и <span class="mono">lh telegram pair</span>.</p>
      <div class="section" style="margin-top:12px"><h2 class="t-section">Ключи моделей</h2>
      ${keyRow("openrouter", "OR", "OpenRouter", "", "не задан")}${keyRow("anthropic", "A", "Anthropic", "", "не задан · нужен для моделей Claude")}${keyRow("kimi", "K", "Kimi", "", "не задан · подписка Kimi Code работает только в интерактивном чате")}</div>
      <div class="section"><div class="section-head"><h2 class="t-section">Telegram</h2>${tg === "paired" ? '<span class="badge success">работает</span>' : tg === "pair" ? '<span class="badge info">шаг 2 из 2</span>' : '<span class="badge outline">шаг 1 из 2</span>'}</div>${tgBody}</div>`;
  }
  function serviceSettings() {
    const s = S();
    const old = s.svc === "outdated";
    return `<h1 class="t-title" style="margin-bottom:12px">Служба и обновления</h1>
      <p class="muted" style="margin:0 0 12px">Служба — часть Little Helper, которая работает в фоне: утренняя сводка, напоминания, Telegram, резервные копии.</p>
      ${setting("Состояние", old ? "Работает с 09:12 · версия 0.0.1, приложение 0.0.2" : `Работает с ${s.svc === "updated" ? "13:31" : "09:12"} · версия 0.0.2, как у приложения`, old ? '<span class="badge warning">есть обновление</span>' : '<span class="badge success">актуальна</span>')}
      ${old ? setting("Что появится", "«Люди» в Памяти, единый поиск, отмена правок документов", '<button class="btn primary" data-act="upd-start">Обновить службу</button>') : ""}
      ${setting("Перезапустить", "Если помощник не отвечает или завис", '<button class="btn" data-act="toast" data-msg="Служба перезапущена за 2 с · окна связки ключей не будет">Перезапустить</button>')}
      ${setting("Отчёт для разработчика", "Состояние службы, версии, последние ошибки. Без ключей, сообщений и фактов", '<button class="btn" data-act="report">Собрать отчёт</button>')}
      ${s.report ? `<div class="callout" style="margin-top:12px"><b>Отчёт сохранён:</b> lh-report-2026-12-04.zip на Рабочем столе · <a href="#" data-act="toast" data-msg="Откроется Finder">Показать в Finder</a>${X('<pre class="code" style="margin-top:8px">{ "lhd": "0.0.1", "app": "0.0.2", "api": 1, "missing": ["people", "search_all", "office_undo"],\n  "secrets": { "chatgpt": "ok", "openrouter": "ok", "telegram": "ok" }, "values": "скрыты" }</pre>')}</div>` : ""}
      <div class="x-only">${setting("Подробности", "", '<span class="mono muted">~/Library/Application Support/LittleHelper/lhd · pid 4412 · api ' + (old ? "1 / нужно 2" : "2") + "</span>")}</div>
      <p class="muted small" style="margin-top:16px">Почему macOS спрашивает про связку ключей: приложение пока не подписано сертификатом Apple, поэтому после каждого обновления macOS переспрашивает один раз. С подписью Developer ID окна исчезнут.</p>`;
  }

  // ---------- states gallery ----------
  function states() {
    const st = (cls, ic, title, text, btns, was, code) => `<div class="state ${cls}"><div class="ic">${icon(ic)}</div><h3>${title}</h3><p>${text}</p><div class="btn-row">${btns}</div>${code ? X(`<details class="more"><summary>Подробности для разработчика</summary><pre class="code">${esc(code)}</pre></details>`) : ""}<div class="was">Было: ${was}</div></div>`;
    return `<div class="screen wide">${head("Ошибки и пустые состояния", "Каждое состояние: что случилось — человеческим языком, одно главное действие. Коды и подробности — только в Расширенном режиме.")}
      <div class="states">
        ${st("err", "service", "Помощник не запущен", "Фоновая служба остановлена — без неё нет ответов, сводки и напоминаний.", '<button class="btn primary" data-act="toast" data-msg="Запускаю… · Служба работает">Запустить</button><button class="btn ghost" data-act="report">Не получается?</button>', "сырое <code>connection refused</code> моноширинным шрифтом", "GET http://127.0.0.1:7421/v1/health → ECONNREFUSED")}
        ${st("warn", "service", "Есть обновление службы", "Приложение новее службы. Работает всё, кроме «Людей» — баннер сверху, а не экран-заглушка.", '<button class="btn primary" data-act="upd-start">Обновить службу</button>', "экран «Обновите её в Терминале: <code>lh service update</code>»", "api 1 < 2 · missing: people, search_all")}
        ${st("warn", "key", "Не выбрано, кто будет отвечать", "Войдите в ChatGPT или добавьте ключ — займёт минуту.", '<button class="btn primary" data-act="toast" data-msg="Откроется браузер для входа в ChatGPT">Войти через ChatGPT</button><button class="btn" data-act="go-keys">Ввести ключ</button>', "«добавьте ключ (<code>lh secret set &lt;провайдер&gt;</code>) или войдите (<code>lh login chatgpt</code>)»", "no_model: no provider with key or login")}
        ${st("", "wifi", "Нет интернета", "Облачная модель недоступна. Модель на этом Mac ответит без сети — медленнее и проще.", '<button class="btn primary" data-act="toast" data-msg="Этот ответ — моделью на Mac (qwen3.5:4b)">Ответить на этом Mac</button><button class="btn ghost" data-act="toast" data-msg="Повторю, когда появится сеть">Повторить</button>', "текст ошибки провайдера на английском", "reqwest: dns error: failed to lookup api.openai.com")}
        ${st("", "cal", "Нет доступа к календарю", "macOS не дала доступ. Без него сводка не видит встреч.", '<button class="btn primary" data-act="toast" data-msg="Откроются Системные настройки → Конфиденциальность → Календари">Открыть Системные настройки</button>', "команда <code>lh calendar connect eventkit</code> на «Сегодня»", "EventKit: authorizationStatus = denied")}
        ${st("err", "projects", "Проект не найден", "Папку «Отчёт Q4» переместили или переименовали.", '<button class="btn primary" data-act="toast" data-msg="Откроется выбор папки">Указать папку</button><button class="btn ghost" data-go="projects">Все проекты</button>', "<code>[not_found] no workspace undefined</code>", "[not_found] no workspace undefined")}
        ${st("", "search", "Поиск: ничего не найдено", "По «Ивн» ничего нет. Ищу по началу слов — попробуйте «Иван».", '<button class="btn" data-act="toast" data-msg="Записано во «Входящие»">Записать: «Ивн»</button><button class="btn primary" data-act="toast" data-msg="Вопрос ушёл помощнику">Спросить помощника</button>', "ложное совпадение «Скрыть или показать боковую панель»", "")}
        ${st("", "chat", "Пустой чат", "Спросите что угодно или попробуйте: «Что у меня сегодня?», «Запиши: позвонить маме в субботу», «Запомни: я пью чай без сахара».", '<button class="btn primary" data-go="chat">Начать разговор</button>', "пустой экран без подсказок", "")}
        ${st("", "tg", "Telegram не привязан", "Бот отвечает «привяжите в приложении» и даёт ссылку, а не команду.", '<button class="btn primary" data-act="go-keys">Привязать по QR</button>', "«<code>lh telegram pair</code>» и «<code>settings.yaml</code>» в ответах бота", "")}
      </div></div>`;
  }

  // ---------- wizard ----------
  const WSTEPS = ["Служба", "Кто отвечает", "Модель", "Что включить", "Попробуйте"];
  LH.WSTEPS = WSTEPS;
  function wizard() {
    const s = S();
    const w = s.wiz;
    const side = WSTEPS.map((n, i) => `<button class="wstep ${i < w.step ? "done" : ""}" ${i === w.step ? 'aria-current="step"' : ""} data-act="wiz-go" data-i="${i}"><span class="n">${i < w.step ? "✓" : i + 1}</span>${n}</button>`).join("");
    const choice = (act, v, cur, ic, b, d, right = "") => `<button class="choice" data-act="${act}" data-v="${v}" aria-pressed="${cur === v}"><span class="ic">${icon(ic)}</span><span><b>${b}</b><span class="d">${d}</span></span>${right}</button>`;
    let body = "";
    const next = (label = "Дальше", dis = false) => `<div class="wiz-foot">${w.step ? '<button class="btn ghost" data-act="wiz-back">Назад</button>' : ""}<span class="push"></span>${w.step < 4 ? '<button class="btn ghost" data-act="wiz-skip">Пропустить</button>' : ""}<button class="btn primary" data-act="wiz-next" ${dis ? "disabled" : ""}>${label}</button></div>`;
    if (w.step === 0) {
      const steps = [["Копирую службу в «Программы»", 1], ["Запускаю в фоне", 2], ["Проверяю связь", 3]];
      body = `<h2>Установим помощника</h2><p class="lead">Little Helper работает в фоне, даже когда окно закрыто: утром соберёт сводку, вовремя напомнит, ответит в Telegram.</p>
        <div class="callout"><b>Сейчас macOS может показать окно про связку ключей.</b> Там будут храниться ваши ключи и вход в ChatGPT. Нажмите <b>«Разрешать всегда»</b> — тогда окно не будет появляться при каждом запуске.</div>
        <div class="keychain-mock" aria-hidden="true"><span class="lock">${icon("lock")}</span><div><b>«lhd» хочет использовать ваш конфиденциальный ключ «little-helper» в связке ключей.</b><div class="muted">Так выглядит окно macOS. Пароль — тот же, что для входа в Mac.</div><div class="fake-btns"><span class="hl">Разрешать всегда</span><span>Отказать</span><span>Разрешить</span></div></div></div>
        ${w.svc === 0 ? "" : `<ul class="steps-list">${steps.map(([n, k]) => `<li class="${w.svc > k ? "done" : w.svc === k ? "run" : "wait"}"><span class="st">${w.svc > k ? "✓" : ""}</span>${n}</li>`).join("")}</ul>`}
        ${w.svc > 3 ? '<p class="ok-line" style="margin-top:12px">Служба работает · версия 0.0.2</p>' : ""}
        ${X('<p class="mono muted" style="margin-top:12px">= lh service install · ~/Library/LaunchAgents/dev.littlehelper.lhd.plist</p>')}
        ${w.svc > 3 ? next() : `<div class="wiz-foot"><span class="push"></span><button class="btn primary" data-act="wiz-svc" ${w.svc ? "disabled" : ""}>${w.svc ? "Устанавливаю…" : "Установить службу"}</button></div>`}`;
    } else if (w.step === 1) {
      let extra = "";
      if (w.auth === "chatgpt") extra = w.signed ? `<p class="ok-line">${icon("check").replace("<svg", '<svg width="16" height="16" style="stroke:currentColor;fill:none;stroke-width:2"')} Вы вошли: marina@example.com</p>` : w.signing ? `<p class="thinking"><span class="dot active"></span>Открыл браузер — войдите в ChatGPT и вернитесь сюда…</p>` : `<button class="btn primary" data-act="wiz-signin">Войти через ChatGPT</button> <span class="muted small">откроется браузер</span>`;
      if (w.auth === "key") extra = w.keySaved ? `<p class="ok-line">Ключ OpenRouter сохранён в связке ключей</p>` : `<div class="field"><label for="wiz-key">Ключ API</label><div class="row-flex"><select class="input" aria-label="Провайдер"><option>OpenRouter</option><option>Anthropic</option><option>OpenAI</option><option>Kimi</option></select><input class="input" id="wiz-key" type="password" placeholder="sk-or-…" style="flex:1" autocomplete="off"><button class="btn primary" data-act="wiz-key">Сохранить</button></div><span class="help">Ключ хранится в связке ключей macOS — то же окно «Разрешать всегда», что и на прошлом шаге.</span></div>`;
      if (w.auth === "local") extra = `<p class="ok-line">Ollama найдена · модель qwen3.5:4b</p><p class="muted small">Без интернета и без отправки данных. Отвечает медленнее и проще облачных моделей.</p>`;
      body = `<h2>Кто будет отвечать?</h2><p class="lead">Помощнику нужна языковая модель. Проще всего — войти в ChatGPT, если у вас есть подписка.</p>
        ${choice("wiz-auth", "chatgpt", w.auth, "cloud", "Войти через ChatGPT", "Подписка Plus или Pro · рекомендуем", '<span class="badge info">облако</span>')}
        ${choice("wiz-auth", "key", w.auth, "key", "У меня есть ключ API", "OpenRouter, Anthropic, OpenAI, Kimi", '<span class="badge info">облако</span>')}
        ${choice("wiz-auth", "local", w.auth, "mac", "Только на этом Mac", "Через Ollama, без интернета", '<span class="badge success">на Mac</span>')}
        <div style="margin-top:12px">${extra}</div>
        ${X('<p class="mono muted">= lh login chatgpt · lh secret set openrouter (через службу, add-daemon-secret-writes)</p>')}
        ${next("Дальше", !(w.signed || w.keySaved || w.auth === "local"))}`;
    } else if (w.step === 2) {
      body = `<h2>Модель по умолчанию</h2><p class="lead">Её можно поменять в любой момент — в строке под полем ввода.</p>
        ${choice("wiz-model", "main", w.model, "sparkle", "ChatGPT", "Лучше всего в разговоре и с документами · рекомендуем", '<span class="badge info">облако</span>')}
        ${choice("wiz-model", "fast", w.model, "bolt", "Быстрая", "Для коротких вопросов и разбора входящих", '<span class="badge info">облако</span>')}
        ${choice("wiz-model", "local", w.model, "mac", "На этом Mac", "Приватно, медленнее", '<span class="badge success">на Mac</span>')}
        ${X('<p class="mono muted">main: chatgpt/gpt-6-luna · fast: chatgpt/gpt-6-mini · local: ollama/qwen3.5:4b</p>')}
        ${next()}`;
    } else if (w.step === 3) {
      const sw = (id, b, d) => `<div class="setting"><div class="txt"><b>${b}</b><span>${d}</span></div><div class="ctl"><input type="checkbox" class="switch" data-act="wiz-mod" data-id="${id}" ${w.mods[id] ? "checked" : ""} aria-label="${b}"></div></div>`;
      body = `<h2>Что включить</h2><p class="lead">Можно начать с малого — всё меняется в Настройках → Модули.</p>
        ${sw("tasks", "Дела и входящие", "Утренняя сводка, «Сегодня», разбор сумбурных мыслей по делам")}
        ${sw("goals", "Цели", "Карточки целей, прогресс и мягкие напоминания")}
        <div class="setting"><div class="txt"><b>Календарь</b><span>${w.cal ? "Подключено: 3 календаря (Работа, Семья, iCloud)" : "Встречи в сводке и подготовка к ним. Google и iCloud — через Календарь macOS"}</span></div><div class="ctl">${w.cal ? '<span class="badge success">подключён</span>' : '<button class="btn" data-act="wiz-cal">Подключить</button>'}</div></div>
        ${w.calAsk ? `<div class="keychain-mock"><span class="lock">${icon("cal")}</span><div><b>«Little Helper» запрашивает доступ к Календарю.</b><div class="muted">Окно macOS — нажмите «Разрешить».</div><div class="fake-btns"><span>Не разрешать</span><span class="hl" data-act="wiz-cal-ok" style="cursor:pointer">Разрешить</span></div></div></div>` : ""}
        <div class="setting"><div class="txt"><b>Telegram</b><span>Писать мысли и задавать вопросы с телефона</span></div><div class="ctl"><span class="muted small">позже: Настройки → Ключи и Telegram</span></div></div>
        ${next()}`;
    } else {
      const tries = [["Что у меня сегодня?", "today", "Сводка по календарю и делам"], ["Запиши: позвонить маме в субботу", "inbox", "Попадёт во «Входящие» с датой"], ["Запомни: я пью чай без сахара", "memory", "Появится в «Памяти» — с кнопкой «Отменить»"]];
      body = `<h2>Готово. Попробуйте</h2><p class="lead">Нажмите на любой запрос — или напишите свой.</p>
        <div class="try-btns">${tries.map(([q, ic, d]) => `<button class="choice" data-act="wiz-try" data-q="${q}"><span class="ic">${icon(ic)}</span><span><b>«${q}»</b><span class="d">${d}</span></span><span class="muted">→</span></button>`).join("")}</div>
        <ul class="check-list" style="margin-top:20px"><li class="ok-line">${icon("check").replace("<svg", '<svg width="14" height="14" style="stroke:currentColor;fill:none;stroke-width:2"')} Служба работает</li><li class="ok-line">${icon("check").replace("<svg", '<svg width="14" height="14" style="stroke:currentColor;fill:none;stroke-width:2"')} Отвечает: ${w.auth === "local" ? "модель на этом Mac" : w.auth === "key" ? "OpenRouter" : "ChatGPT"}</li><li class="${w.cal ? "ok-line" : "muted"}">${w.cal ? icon("check").replace("<svg", '<svg width="14" height="14" style="stroke:currentColor;fill:none;stroke-width:2"') + " Календарь подключён" : "Календарь не подключён — можно позже"}</li></ul>
        <div class="wiz-foot"><button class="btn ghost" data-act="wiz-back">Назад</button><span class="push"></span><button class="btn primary" data-act="wiz-finish">Открыть Little Helper</button></div>`;
    }
    return `<div class="wiz"><aside class="wiz-side"><div class="brand"><span class="logo">${icon("sparkle")}</span>Little Helper</div>${side}<div class="grow"></div><p class="muted small">Каждый шаг можно пройти заново: ⌘K → «Настроить заново».</p></aside><div class="wiz-main"><div class="wiz-in"><div class="caption muted" style="margin-bottom:8px">Шаг ${w.step + 1} из 5</div>${body}</div></div></div>`;
  }

  LH.render = { overview, wizard, today, inbox, chat, projects, project, goals, memory, person, search, system, settings, states };
})();
