/* Little Helper prototypes v1 — fake data and screen rendering (no framework).
   Each screen is a function returning HTML; interactive state lives in LH.state (app.js). */
(function () {
  "use strict";
  const LH = (window.LH = window.LH || {});

  // ---------- icons: 16×16 outline, one stroke width ----------
  const P = {
    today: '<circle cx="8" cy="8" r="3"/><path d="M8 1.5v1.5M8 13v1.5M1.5 8H3M13 8h1.5M3.4 3.4l1 1M11.6 11.6l1 1M3.4 12.6l1-1M11.6 4.4l1-1"/>',
    inbox: '<path d="M2 9h3l1 2h4l1-2h3"/><path d="M3.6 3h8.8L14 9v3.5a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V9z"/>',
    next: '<path d="M6.5 4h7.5M6.5 8h7.5M6.5 12h7.5"/><path d="M2 4l1 1 1.6-2M2 8.5h2.5M2 12.5h2.5"/>',
    goals: '<circle cx="8" cy="8" r="6"/><circle cx="8" cy="8" r="3.2"/><circle cx="8" cy="8" r=".6"/>',
    chat: '<path d="M3 2.5h10a1 1 0 0 1 1 1V10a1 1 0 0 1-1 1H7.5L4.5 13.5V11H3a1 1 0 0 1-1-1V3.5a1 1 0 0 1 1-1z"/>',
    memory: '<path d="M8 2 2 5l6 3 6-3z"/><path d="M2 8l6 3 6-3M2 11l6 3 6-3"/>',
    settings: '<path d="M2 4h6M11 4h3M2 8h2M7 8h7M2 12h8M13 12h1"/><circle cx="9.5" cy="4" r="1.5"/><circle cx="5.5" cy="8" r="1.5"/><circle cx="11.5" cy="12" r="1.5"/>',
    activity: '<path d="M1.5 8.5h3l2-5 3 9 2-4h3"/>',
    models: '<rect x="4" y="4" width="8" height="8" rx="1"/><path d="M6.5 6.5h3v3h-3zM6 1.5V4M10 1.5V4M6 12v2.5M10 12v2.5M1.5 6H4M1.5 10H4M12 6h2.5M12 10h2.5"/>',
    permissions: '<path d="M8 1.5 3 3.5v4c0 3.2 2.1 5.6 5 7 2.9-1.4 5-3.8 5-7v-4z"/><path d="M6 8l1.5 1.5L10.5 6.5"/>',
    mcplog: '<path d="M6 1.5v3M10 1.5v3M4 4.5h8v3a4 4 0 0 1-8 0zM8 11.5v3"/>',
    memdebug: '<circle cx="7" cy="7" r="4.5"/><path d="M10.4 10.4 14 14"/>',
    overview: '<rect x="2" y="2" width="5" height="5" rx="1"/><rect x="9" y="2" width="5" height="5" rx="1"/><rect x="2" y="9" width="5" height="5" rx="1"/><rect x="9" y="9" width="5" height="5" rx="1"/>',
    design: '<path d="M8 14A6 6 0 1 1 14 8c0 1.7-1.3 2.5-2.5 2.5H10a1.3 1.3 0 0 0-1 2.1c.3.4.1 1.4-1 1.4z"/><circle cx="5" cy="7" r=".8"/><circle cx="8" cy="4.6" r=".8"/><circle cx="11" cy="7" r=".8"/>',
    quick: '<path d="M9 1.5 3 9h5l-1 5.5L13 7H8z"/>',
    goal: '<circle cx="8" cy="8" r="6"/><circle cx="8" cy="8" r="3.2"/><circle cx="8" cy="8" r=".6"/>',
    plus: '<path d="M8 3v10M3 8h10"/>',
    clip: '<path d="M13 7.5 8 12.5a3.2 3.2 0 0 1-4.5-4.5l5.3-5.3a2.1 2.1 0 0 1 3 3L6.5 11a1.1 1.1 0 0 1-1.5-1.5L10 4.5"/>',
    close: '<path d="M4 4l8 8M12 4l-8 8"/>',
    send: '<path d="M8 13V3M3.5 7.5 8 3l4.5 4.5"/>',
    stop: '<rect x="4" y="4" width="8" height="8" rx="1.5"/>',
    sidebar: '<rect x="2" y="3" width="12" height="10" rx="1.5"/><path d="M6 3v10"/>',
    back: '<path d="M10 3 5 8l5 5"/>',
    pin: '<path d="M9.5 2 14 6.5l-2.5.8-2.5 2.5.3 3L8 14 2 8l1.2-1.3 3 .3 2.5-2.5z"/>',
  };
  const icon = (n) => `<svg viewBox="0 0 16 16" aria-hidden="true">${P[n] || ""}</svg>`;
  LH.icon = icon;
  const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  LH.esc = esc;
  const kbd = (k) => `<span class="kbd">${k}</span>`;
  const x = (html) => `<span class="x-only">${html}</span>`;

  // ---------- screen registry ----------
  LH.screens = [
    { id: "today", title: "Сегодня", icon: "today", nav: "prod", key: "1", note: "Календарь дня, 3–5 действий, «Ожидаю», цели недели. Расширенный: «почему это» и источник у каждого пункта." },
    { id: "inbox", title: "Входящие", icon: "inbox", nav: "prod", key: "2", note: "Разбор: агент предлагает действие одной строкой → Принять / Изменить / Позже. Расширенный: уверенность, разобранная дата, модель." },
    { id: "next", title: "Действия", icon: "next", nav: "prod", key: "3", note: "Следующие действия по контекстам, фильтр «что сейчас». Клик по строке — инспектор. Расширенный: таблица с колонками." },
    { id: "goals", title: "Цели", icon: "goals", nav: "prod", key: "4", note: "Карточки с прогрессом, статусом и следующим шагом; цель без движения выделена." },
    { id: "goal", title: "Страница цели", icon: "goal", nav: null, note: "Одна лента: анализ → следующие шаги → прогресс → рефлексия. Источники у каждого утверждения." },
    { id: "chat", title: "Чат", icon: "chat", nav: "core", key: "5", note: "Стриминг ответа, свёрнутые шаги агента, «Использованы факты (3)», карточка подтверждения с диффом. Отправьте сообщение — увидите стриминг и «Стоп»." },
    { id: "memory", title: "Память", icon: "memory", nav: "core", key: "6", note: "Факты · Предложено · История. Исправить / Забыть / Закрепить у каждого факта." },
    { id: "settings", title: "Настройки", icon: "settings", nav: "bottom", key: ",", note: "Модули (выключите «Продуктивность и цели» — исчезнут 4 экрана), тон и частота напоминаний, память и бэкап, MCP." },
    { id: "quick", title: "Быстрый ввод", icon: "quick", nav: null, note: "Окно ⌥⇧Space поверх любых приложений: Enter — во «Входящие», ⌘Enter — спросить." },
    { id: "activity", title: "Активность", icon: "activity", nav: "ext", key: "", note: "Журнал запусков агента и фоновых задач; клик — трасса шагов с JSON." },
    { id: "models", title: "Модели и расход", icon: "models", nav: "ext", note: "Провайдеры и статус ключей, правила маршрута, расход по дням и моделям." },
    { id: "permissions", title: "Разрешения", icon: "permissions", nav: "ext", note: "Профили автономии по категориям действий, «всегда разрешено» с отзывом, запреты." },
    { id: "mcplog", title: "Журнал MCP", icon: "mcplog", nav: "ext", note: "Запросы внешних клиентов (Claude, Cursor, Codex) к памяти." },
    { id: "memdebug", title: "Отладка памяти", icon: "memdebug", nav: "ext", note: "Поиск с объяснением ранжирования: основы слов, сущности, RRF; переиндексация." },
    { id: "overview", title: "Все экраны", icon: "overview", nav: null, note: "" },
    { id: "design", title: "Дизайн-система", icon: "design", nav: null, note: "Токены: цвета ролей в обеих темах, шрифт, отступы, радиусы, компоненты и состояния агента." },
  ];
  LH.screen = (id) => LH.screens.find((s) => s.id === id);

  // ---------- fake data ----------
  const D = (LH.data = {
    events: [
      { t: "09:30–09:45", title: "Планёрка", past: true },
      { t: "12:00–13:00", title: "Обед с Олегом", where: "Кафе «Хлеб и вино»" },
      { t: "15:00–16:00", title: "Созвон с Анной: отчёт Q4", where: "Zoom", badge: "готовлю материалы" },
      { t: "18:30–19:30", title: "Тренировка: интервалы", where: "Стадион" },
    ],
    actions: [
      { id: 1, title: "Отправить Анне план отчёта Q4", ctx: "@компьютер", est: "25 мин", due: "сегодня", project: "Отчёт Q4", goal: null, why: "Срок сегодня · созвон в 15:00 · окно 11:30–12:00 свободно", src: "Входящие, 27 нояб." },
      { id: 2, title: "Позвонить в клинику, перенести приём", ctx: "@телефон", est: "5 мин", due: "", project: "", why: "Короткое · клиника работает до 13:00", src: "Telegram, вчера" },
      { id: 3, title: "Выбрать беговые кроссовки (2–3 модели)", ctx: "@компьютер", est: "30 мин", due: "", project: "Полумарафон", goal: "Полумарафон", why: "Следующий шаг цели «Полумарафон» · не двигалась 9 дней", src: "Цель «Полумарафон»" },
      { id: 4, title: "Прочитать замечания юриста к договору аренды", ctx: "@компьютер", est: "20 мин", due: "чт, 3 дек", project: "Квартира", why: "Срок через 2 дня · нужна высокая энергия — утро подходит", src: "Почта, 30 нояб." },
      { id: 5, title: "Купить батарейки для датчиков дыма", ctx: "@город", est: "10 мин", due: "", project: "", why: "По пути на обед (рядом магазин)", src: "Быстрый ввод, 29 нояб." },
    ],
    waiting: [{ who: "Олег", what: "смета ремонта кухни", asked: "25 нояб.", due: "сегодня" }],
    goals: [
      { id: "run", title: "Пробежать полумарафон 21 км", kind: "Личная · до 17 мая", status: ["warning", "Отстаёт"], kr: "Длинная пробежка: 12 из 21 км", pct: 57, plan: 64, next: "Выбрать беговые кроссовки", review: "пт, 4 дек", fw: "WOOP" },
      { id: "eng", title: "Английский: уровень B2 к сентябрю", kind: "Личная · до 1 сент.", status: ["success", "В графике"], kr: "Занятия: 34 из 120 · пробный тест 61/100", pct: 31, plan: 28, next: "Урок с преподавателем, чт 19:00", review: "пт, 4 дек", fw: "OKR" },
      { id: "beta", title: "Выпустить бета-версию Little Helper", kind: "Проектная · до 31 янв.", status: ["success", "В графике"], kr: "Изменения: 9 из 14 закрыто", pct: 64, plan: 60, next: "Прототипы интерфейса на ревью", review: "пн, 7 дек", fw: "Вехи" },
      { id: "read", title: "Читать 20 книг в год", kind: "Личная · до 31 дек.", status: ["neutral", "Пауза"], kr: "Книги: 14 из 20", pct: 70, plan: 92, next: "Нет следующего действия", review: "—", fw: "Привычка", stuck: true },
    ],
    inbox: [
      { id: "a", raw: "отчет q4 анне до пятницы", src: "Быстрый ввод", at: "сегодня, 09:12",
        kind: "Действие", what: "Отправить Анне черновик отчёта Q4", chips: ["@компьютер", "45 мин", "проект «Отчёт Q4»"], date: "пт, 4 дек, 18:00",
        x: "Уверенность 0,91 · «до пятницы» → <span class='mono'>Before(Weekday(Fri))</span> → 2026-12-04T18:00+03:00 (правило из памяти: «конец дня = 18:00») · gpt-6-luna · 412 ток." },
      { id: "b", raw: "посмотреть кроссовки для бега, старые совсем стёрлись", src: "Telegram", at: "вчера, 21:40",
        kind: "Действие · цель «Полумарафон»", what: "Выбрать беговые кроссовки (2–3 модели)", chips: ["@компьютер", "30 мин"], date: "",
        x: "Уверенность 0,84 · связь с целью по сущности «бег» · gpt-6-luna · 388 ток." },
      { id: "c", raw: "Олег прислал смету, надо ответить", src: "Почта", at: "вчера, 18:05",
        kind: "Можно сразу — 2 минуты", what: "Ответить Олегу: смета получена, вопросы по пунктам 4 и 7", chips: ["@компьютер", "2 мин"], date: "", now: true,
        x: "Правило двух минут · черновик готов (12 строк) · отправка — только после подтверждения · gpt-6-luna · 1 020 ток." },
      { id: "d", raw: "идея: автоматически собирать фото с телефона в архив по месяцам", src: "Быстрый ввод", at: "28 нояб.",
        kind: "Когда-нибудь", what: "Автоматизировать архив фото по месяцам", chips: ["список «Когда-нибудь»"], date: "",
        x: "Уверенность 0,77 · нет срока и следующего шага → «Когда-нибудь» · gpt-6-luna · 301 ток." },
      { id: "e", raw: "Договор аренды (PDF, 12 стр.)", src: "Почта · вложение", at: "27 нояб.",
        kind: "Справка", what: "Сохранить в документы проекта «Квартира»", chips: ["без действия"], date: "",
        x: "Распознан документ без поручения · проект по отправителю (арендодатель) · gpt-6-luna · 266 ток." },
    ],
    nextByCtx: [
      ["@компьютер", [
        [1, "Отправить Анне план отчёта Q4", "Отчёт Q4", "сегодня", "27 нояб."],
        [3, "Выбрать беговые кроссовки (2–3 модели)", "Полумарафон", "", "30 нояб."],
        [4, "Прочитать замечания юриста к договору аренды", "Квартира", "чт, 3 дек", "30 нояб."],
        [6, "Свести расходы за ноябрь в таблицу", "Финансы", "пн, 7 дек", "1 дек."],
        [7, "Записаться на пробный тест по английскому", "Английский B2", "", "24 нояб."],
      ]],
      ["@телефон", [
        [2, "Позвонить в клинику, перенести приём", "", "", "30 нояб."],
        [8, "Написать маме про выходные", "", "", "1 дек."],
      ]],
      ["@город", [
        [5, "Купить батарейки для датчиков дыма", "", "", "29 нояб."],
        [9, "Забрать посылку на почте", "", "сб, 5 дек", "28 нояб."],
      ]],
      ["@дом", [[10, "Разобрать шкаф с документами", "Квартира", "", "15 нояб."]]],
      ["@разговор: Олег", [[11, "Обсудить сроки ремонта кухни", "Квартира", "", "25 нояб."]]],
    ],
    facts: [
      { id: 1, text: "Анна Иванова — руководитель, отчёты ждёт по пятницам до 18:00.", scope: "Проект «Отчёт Q4»", src: "из чата, 12 нояб.", valid: "с 1 сент. 2026", pinned: true, trust: 0.95, inPrompt: true },
      { id: 2, text: "В отчётах используйте оформление по ГОСТ 7.32.", scope: "Личное", src: "вы сказали, 3 нояб.", valid: "бессрочно", pinned: true, trust: 1, inPrompt: true },
      { id: 3, text: "Конец рабочего дня — 18:00; «утро» значит 09:00.", scope: "Личное", src: "настройки времени, 20 нояб.", valid: "бессрочно", pinned: false, trust: 1, inPrompt: true },
      { id: 4, text: "Бегаете 2–3 раза в неделю, длинная пробежка — по субботам.", scope: "Цель «Полумарафон»", src: "из чата, 22 нояб.", valid: "с 1 нояб. 2026", pinned: false, trust: 0.8, inPrompt: false },
      { id: 5, text: "Олег — прораб по ремонту кухни, телефон в контактах.", scope: "Проект «Квартира»", src: "из письма, 18 нояб.", valid: "до конца ремонта", pinned: false, trust: 0.85, inPrompt: false },
    ],
    proposed: [
      { id: "p1", text: "Созвоны с Анной обычно в 15:00 по вторникам.", src: "из календаря, 3 совпадения" },
      { id: "p2", text: "Предпочитаете короткие письма без вступлений.", src: "из чата, 30 нояб." },
      { id: "p3", text: "Размер беговых кроссовок — 43.", src: "из Telegram, вчера" },
    ],
    history: [
      ["сегодня, 09:14", "Агент запомнил", "«Тренировки по вторникам и четвергам в 18:30».", "a41c9e2"],
      ["вчера, 22:03", "Вы исправили", "«Отчёты по пятницам» → «Отчёты по пятницам до 18:00».", "7f02b13"],
      ["вчера, 22:01", "Вы закрепили", "«В отчётах используйте оформление по ГОСТ 7.32».", "7f02b13"],
      ["30 нояб., 10:40", "Вы забыли", "«Живёте на Садовой» — устарело.", "c9a8e10"],
      ["28 нояб., 08:00", "Бэкап", "Сохранено 1 214 фактов в git.", "51be077"],
    ],
  });

  // ---------- helpers ----------
  const head = (title, lead, right = "") => `<div class="screen-head"><div><h1 class="t-title">${title}</h1>${lead ? `<p class="lead">${lead}</p>` : ""}</div><div class="btn-row">${right}</div></div>`;
  const statusBadge = ([kind, label]) => `<span class="badge ${kind === "neutral" ? "" : kind}">${label}</span>`;
  const progress = (pct, cls = "") => `<div class="progress ${cls}" role="progressbar" aria-valuenow="${pct}" aria-valuemin="0" aria-valuemax="100"><i style="width:${pct}%"></i></div>`;

  // ---------- screens ----------
  const R = (LH.render = {});

  R.overview = () => {
    const card = (s) => `<button class="card click ov-card" data-go="${s.id}"><h3>${icon(s.icon)}${s.title}${s.nav === "ext" ? ' <span class="badge info">Расширенный</span>' : ""}</h3><span class="muted">${s.note}</span></button>`;
    const main = LH.screens.filter((s) => s.nav !== "ext" && s.note && s.id !== "design");
    const ext = LH.screens.filter((s) => s.nav === "ext");
    return `<div class="screen wide">${head("Little Helper — прототипы интерфейса v1", "Статичный кликабельный прототип на фейковых данных. Цель ревью — направление: спокойствие, плотность, понятность для нетехнического человека.")}
    <div class="callout" style="margin-bottom:var(--space-6)"><div class="row-flex"><b>Как смотреть:</b> ${kbd("⌘K")} палитра команд · переключатели «Простой / Расширенный» и темы над окном · ${kbd("⌘1")}…${kbd("⌘6")} экраны · ${kbd("⌘\\")} скрыть боковую панель · ${kbd("Esc")} закрыть панель</div></div>
    <h2 class="t-section" style="margin-bottom:var(--space-3)">Экраны для всех</h2><div class="grid3">${main.map(card).join("")}</div>
    <h2 class="t-section" style="margin:var(--space-7) 0 var(--space-3)">Только в Расширенном режиме (в Простом — через ⌘K)</h2><div class="grid3">${ext.map(card).join("")}</div>
    <h2 class="t-section" style="margin:var(--space-7) 0 var(--space-3)">Основа</h2><div class="grid3">${card(LH.screen("design"))}</div>
    <div class="section"><h2 class="t-section">Что важно оценить</h2><ol class="muted" style="padding-left:20px;margin:var(--space-2) 0 0">
      <li>Тихая палитра с одним синим акцентом: хватает ли контраста и не скучно ли.</li>
      <li>Плотность: строка 32 px, текст 13 px в списках и 15 px в чате и карточках.</li>
      <li>Простой режим понятен без объяснений; Расширенный только добавляет детали и не переставляет элементы.</li>
      <li>Карточка подтверждения: можно ли своими словами сказать, что произойдёт и можно ли отменить.</li>
      <li>Тёмная тема на равных со светлой.</li></ol></div></div>`;
  };

  R.today = () => {
    const st = LH.state;
    const acts = D.actions.map((a) => {
      const done = st.done.has(a.id);
      return `<div class="row wrap ${done ? "done" : ""}"><input type="checkbox" class="check round" data-act="toggle-done" data-id="${a.id}" ${done ? "checked" : ""} aria-label="Сделано: ${esc(a.title)}">
        <span class="title">${a.title}</span><span class="meta"><span class="chip ctx">${a.ctx}</span>${a.due ? `<span class="chip due">${a.due === "сегодня" ? "срок сегодня" : "до " + a.due}</span>` : ""}<span class="num">${a.est}</span></span>
        <span class="why x-only">Почему: ${a.why} · источник: ${a.src}</span></div>`;
    }).join("");
    const ev = D.events.map((e, i) => `${i === 1 ? '<div class="now-line">Сейчас 11:20</div>' : ""}<div class="event ${e.past ? "past" : ""}"><time>${e.t}</time><span>${e.title}${e.where ? ` <span class="muted small">· ${e.where}</span>` : ""}</span>${e.badge ? `<span class="badge info">${e.badge}</span>` : "<span></span>"}</div>`).join("");
    const goals = D.goals.slice(0, 3).map((g) => `<button class="card click goal-card" data-go="goal"><div class="between"><b>${g.title}</b></div>${progress(g.pct, g.status[0] === "warning" ? "warn" : "")}<span class="small muted">${g.kr}</span></button>`).join("");
    return `<div class="screen center">
      <h1 class="t-display">Сегодня</h1>
      <div class="agent-line"><time>вт, 1 декабря</time><span aria-hidden="true">·</span><span>3 встречи, 2 срока, во входящих 5. Начните с плана отчёта — до созвона 3,5 часа.</span></div>
      <div class="small muted x-only" style="margin-top:4px">Сводка собрана в 08:00 · gpt-6-luna · 1 240 ток. · 0,002 $ · <button class="link-btn" data-act="toast" data-msg="Скопировано: lh brief --date 2026-12-01">CLI</button></div>
      <section class="section"><div class="section-head"><h2 class="t-section">Календарь</h2><span class="small muted">4 события</span></div><div class="events">${ev}</div></section>
      <section class="section"><div class="section-head"><h2 class="t-section">Следующие действия</h2><button class="link-btn small" data-go="next">Все действия →</button></div><div class="list">${acts}</div></section>
      <section class="section"><div class="section-head"><h2 class="t-section">Ожидаю</h2><span class="small muted">срок подошёл</span></div>
        ${D.waiting.map((w) => `<div class="row"><span class="dot warn" aria-hidden="true"></span><span class="title"><b style="font-weight:500">${w.who}</b> — ${w.what} <span class="muted small">· просили ${w.asked}</span></span><button class="btn sm" data-act="toast" data-msg="Черновик напоминания Олегу готов — откроется в чате">Черновик напоминания</button></div>`).join("")}</section>
      <section class="section"><button class="inbox-link" data-go="inbox"><span><b style="font-weight:500">Во входящих 5</b> <span class="muted">· самому старому 4 дня</span></span><span class="link-btn">Разобрать (≈ 2 мин) →</span></button></section>
      <section class="section"><div class="section-head"><h2 class="t-section">Цели недели</h2><button class="link-btn small" data-go="goals">Все цели →</button></div><div class="grid3">${goals}</div></section>
      <section class="section"><div class="section-head"><h2 class="t-section">Вечером</h2></div><div class="row"><input type="checkbox" class="check round" aria-label="Сделано"><span class="title">Позвонить родителям</span><span class="meta"><span class="chip ctx">@телефон</span></span></div></section>
    </div>`;
  };

  R.inbox = () => {
    const st = LH.state;
    const left = D.inbox.filter((i) => !st.resolved[i.id]).length;
    const cards = D.inbox.map((i) => {
      const r = st.resolved[i.id];
      if (r) return `<div class="card clarify"><div class="resolved-line"><span class="ok">✓ ${r}</span><span class="muted">— ${i.what}</span><span style="margin-left:auto"></span><button class="btn ghost sm" data-act="unresolve" data-id="${i.id}">Отменить</button></div></div>`;
      const editing = st.editing === i.id;
      return `<article class="card clarify" aria-label="${esc(i.raw)}">
        <div class="raw"><q>${i.raw}</q><div class="small muted" style="margin-top:4px">${i.src} · ${i.at}</div></div>
        <div class="proposal">
          <div class="small muted" style="margin-bottom:4px">Предложение агента · ${i.kind}</div>
          ${editing ? `<div class="stack"><input class="input" style="width:100%" value="${esc(i.what)}" aria-label="Формулировка"><div class="row-flex"><select class="input"><option>@компьютер</option><option>@телефон</option><option>@город</option></select><input class="input" value="${i.date || ""}" placeholder="Срок, например «в пятницу»"><span class="small muted">Исправление сохранится как пример для разбора</span></div></div>`
            : `<div class="row-flex"><span class="what">${i.what}</span>${i.date ? `<span class="chip date" title="Дату посчитал код, не модель">${i.date}</span>` : ""}${i.chips.map((c) => `<span class="chip ctx">${c}</span>`).join("")}</div>`}
          <div class="detail x-only">${i.x}</div>
          <div class="btn-row" style="margin-top:var(--space-4)">
            ${i.now ? `<button class="btn primary" data-act="resolve" data-id="${i.id}" data-msg="Черновик открыт в чате — ждёт подтверждения отправки">Сделать сейчас</button><button class="btn" data-act="resolve" data-id="${i.id}" data-msg="В «Следующие действия»">В действия</button>`
              : `<button class="btn primary" data-act="resolve" data-id="${i.id}" data-msg="${i.kind.startsWith("Когда") ? "В «Когда-нибудь»" : i.kind === "Справка" ? "В документы «Квартира»" : "В «Следующие действия»"}">${editing ? "Сохранить" : "Принять"} ${kbd("⏎")}</button>`}
            <button class="btn" data-act="edit" data-id="${i.id}">${editing ? "Отмена" : "Изменить"} ${editing ? "" : kbd("E")}</button>
            <button class="btn ghost" data-act="resolve" data-id="${i.id}" data-msg="Отложено до завтра">Позже</button>
          </div></div></article>`;
    }).join("");
    return `<div class="screen center">${head("Входящие", left ? `${left} из 5 не разобрано · самому старому 4 дня` : "Всё разобрано", `<button class="btn" data-act="accept-all">Принять все предложения</button>`)}
      ${left === 0 ? `<div class="card" style="text-align:center;padding:var(--space-8)"><h2 class="t-title">Входящие пусты</h2><p class="muted">Новое появится из быстрого ввода ⌥⇧Space и из Telegram.</p><button class="btn" data-go="today">К «Сегодня»</button></div>` : ""}
      <div class="stack">${cards}</div></div>`;
  };

  R.next = () => {
    const st = LH.state;
    const f = st.ctxFilter;
    const groups = D.nextByCtx.filter(([c]) => f === "Все" || c.startsWith(f));
    const rows = (items) => items.map(([id, t, p, due]) => `<div class="row ${st.sel === id ? "selected" : ""} ${st.done.has(id) ? "done" : ""}" data-act="open-task" data-id="${id}" tabindex="0" role="button" aria-label="${esc(t)}">
      <input type="checkbox" class="check round" data-act="toggle-done" data-id="${id}" ${st.done.has(id) ? "checked" : ""} aria-label="Сделано">
      <span class="title">${t}</span><span class="meta">${p ? `<span>${p}</span>` : ""}${due ? `<span class="chip due">${due === "сегодня" ? "срок сегодня" : "до " + due}</span>` : ""}</span></div>`).join("");
    const table = `<div class="table-wrap"><table class="data"><thead><tr><th style="width:28px"><input type="checkbox" class="check" aria-label="Выбрать все"></th><th>Действие</th><th>Контекст</th><th>Проект</th><th>Срок</th><th>Создано</th></tr></thead><tbody>
      ${groups.flatMap(([c, items]) => items.map(([id, t, p, due, cr]) => `<tr class="click ${st.sel === id ? "selected" : ""}" data-act="open-task" data-id="${id}"><td><input type="checkbox" class="check" aria-label="Выбрать"></td><td>${t}</td><td><span class="chip ctx">${c}</span></td><td>${p || "—"}</td><td>${due || "—"}</td><td class="muted">${cr}</td></tr>`)).join("")}</tbody></table></div>`;
    const ctxs = ["Все", "@компьютер", "@телефон", "@город", "@дом", "@разговор"];
    return `<div class="screen ${"wide"}">${head("Следующие действия", "Что сейчас? Выберите, где вы — список сократится.", `<button class="btn" data-act="toast" data-msg="Новая задача — во «Входящие» (⌥⇧Space)">${icon("plus").replace("<svg", '<svg width="14" height="14" style="stroke:currentColor;fill:none;stroke-width:1.5"')} Добавить</button>`)}
      <div class="row-flex" style="margin-bottom:var(--space-5)"><div class="seg" role="group" aria-label="Контекст">${ctxs.map((c) => `<button aria-pressed="${f === c}" data-act="ctx" data-ctx="${c}">${c}</button>`).join("")}</div>
        <span class="x-only row-flex"><select class="input"><option>Время: любое</option><option>до 15 мин</option><option>до 1 ч</option></select><select class="input"><option>Энергия: любая</option><option>низкая</option><option>высокая</option></select></span></div>
      <div class="s-only">${groups.map(([c, items]) => `<section style="margin-bottom:var(--space-6)"><div class="section-head"><h2 class="t-section">${c}</h2><span class="small muted num">${items.length}</span></div><div class="list">${rows(items)}</div></section>`).join("")}</div>
      <div class="x-only">${table}<p class="small muted" style="margin-top:var(--space-3)">Выделите несколько строк — появятся массовые действия: «Сделано», «Перенести», «Сменить контекст».</p></div>
      <section class="section"><div class="row-flex"><button class="btn ghost">Ожидаю · 3</button><button class="btn ghost">Когда-нибудь · 12</button><button class="btn ghost">Проекты · 6</button></div></section></div>`;
  };

  LH.taskInspector = (id) => {
    const all = D.nextByCtx.flatMap(([c, items]) => items.map((i) => [c, ...i]));
    const it = all.find((i) => i[1] === id) || all[0];
    const [ctx, , title, project, due, created] = it;
    const a = D.actions.find((x) => x.id === id);
    return `<div class="inspector-head"><span class="small muted">Действие</span><button class="icon-btn" data-act="close-inspector" aria-label="Закрыть (Esc)">${icon("close")}</button></div>
      <h2 class="t-title" style="font-size:17px;line-height:24px;margin-bottom:var(--space-4)">${title}</h2>
      <dl class="kv"><dt>Контекст</dt><dd><span class="chip ctx">${ctx}</span></dd><dt>Оценка</dt><dd>${a ? a.est : "15 мин"}</dd><dt>Срок</dt><dd>${due || "нет"}</dd><dt>Проект</dt><dd>${project || "—"}</dd><dt>Создано</dt><dd>${created}</dd><dt>Источник</dt><dd>${a ? a.src : "Быстрый ввод"}</dd></dl>
      <div class="btn-row" style="margin:var(--space-5) 0"><button class="btn primary" data-act="toggle-done" data-id="${id}">Сделано</button><button class="btn">Перенести</button><button class="btn ghost">В проект…</button></div>
      <h3 class="t-section">Заметки</h3><p class="muted">${id === 1 ? "Структура: итоги, отклонения от плана, риски. Анна просила короче, чем в Q3." : "Нет заметок."}</p>
      <div class="x-only"><hr class="divider"><h3 class="t-section">Подробности</h3><pre class="code">lh task show ${id}
status: next
context: "${ctx}"
created_by: clarify (gpt-6-luna)
corrections: 1</pre></div>`;
  };

  R.goals = () => {
    const cards = D.goals.map((g) => `<button class="card click goal-card" data-go="goal">
      <div class="between"><h3>${g.title}</h3>${statusBadge(g.status)}</div>
      <span class="small muted">${g.kind}</span>
      <div>${progress(g.pct, g.status[0] === "warning" ? "warn" : g.status[0] === "neutral" ? "muted" : "")}<div class="between small" style="margin-top:6px"><span>${g.kr}</span><span class="muted num x-only">план ${g.plan}%</span></div></div>
      ${g.stuck ? `<div class="callout warn small">Нет следующего действия — цель не двигается</div>` : `<div class="small"><span class="muted">Следующий шаг:</span> ${g.next}</div>`}
      <div class="small muted">Рефлексия: ${g.review} <span class="x-only">· фреймворк ${g.fw}</span></div></button>`).join("");
    return `<div class="screen wide">${head("Цели", "4 цели · 3 активны, 1 на паузе", `<button class="btn primary" data-act="toast" data-msg="Новая цель: агент задаст 3–5 вопросов в чате">Новая цель</button>`)}
      <div class="grid2">${cards}</div>
      <section class="section x-only"><div class="section-head"><h2 class="t-section">Ключевые результаты</h2></div><div class="table-wrap"><table class="data"><thead><tr><th>Цель</th><th>Результат</th><th class="r">План</th><th class="r">Факт</th><th>Источник</th><th>Напоминаний за 7 дней</th></tr></thead><tbody>
        <tr><td>Полумарафон</td><td>Длинная пробежка, км</td><td class="r">13,5</td><td class="r">12</td><td>календарь, метка #бег</td><td>2 из 3</td></tr>
        <tr><td>Английский B2</td><td>Занятий</td><td class="r">33</td><td class="r">34</td><td>вручную</td><td>1 из 3</td></tr>
        <tr><td>Бета-версия</td><td>Изменений закрыто</td><td class="r">8</td><td class="r">9</td><td>git, openspec</td><td>0 из 2</td></tr>
        <tr><td>Чтение</td><td>Книг</td><td class="r">18</td><td class="r">14</td><td>вручную</td><td>пауза</td></tr></tbody></table></div></section></div>`;
  };

  R.goal = () => {
    const weeks = [4, 5, 6, 6, 7, 8, 8, 10, 9, 12];
    const max = 21;
    const w = 300, h = 80;
    const pts = weeks.map((v, i) => `${(i / (weeks.length - 1)) * w},${h - (v / max) * h}`).join(" ");
    const target = weeks.map((_, i) => `${(i / (weeks.length - 1)) * w},${h - ((5 + i * 0.95) / max) * h}`).join(" ");
    const spark = `<svg viewBox="-4 -4 ${w + 8} ${h + 8}" width="100%" height="96" role="img" aria-label="Длинная пробежка по неделям: от 4 до 12 км; план — 13,5 км"><polyline points="${target}" fill="none" style="stroke:var(--border-strong)" stroke-width="1.5" stroke-dasharray="4 4"/><polyline points="${pts}" fill="none" style="stroke:var(--accent-solid)" stroke-width="2"/><circle cx="${w}" cy="${h - (12 / max) * h}" r="3.5" style="fill:var(--accent-solid)"/></svg>`;
    return `<div class="screen center">
      <button class="btn ghost sm" data-go="goals" style="margin-left:-8px">${icon("back").replace("<svg", '<svg width="14" height="14" style="stroke:currentColor;fill:none;stroke-width:1.5"')} Цели</button>
      <div class="screen-head" style="margin-top:var(--space-3)"><div><h1 class="t-title">Пробежать полумарафон 21 км</h1><div class="row-flex" style="margin-top:var(--space-2)"><span class="badge warning">Отстаёт</span><span class="small muted">Личная · до 17 мая · фреймворк WOOP</span><span class="privacy"><span class="dot local"></span>только на устройстве</span></div></div>
        <div class="btn-row"><select class="input" aria-label="Напоминания"><option>Напоминания: как в настройках</option><option>Своё: мягко, раз в неделю</option></select></div></div>
      <div class="goal-feed">
        <section><h2 class="t-section"><span class="n">1</span>Анализ</h2>
          <div class="stack" style="margin-top:var(--space-3)">
            <div class="row-flex"><span class="badge success">✓ измерима</span><span class="badge success">✓ есть срок</span><span class="badge success">✓ план «если–то»</span></div>
            <p style="margin:0"><b style="font-weight:500">Сейчас:</b> бегаете 2–3 раза в неделю, длинная пробежка 12 км. <span class="src">— <a href="#" data-go="memory">память, 22 нояб.</a>, <a href="#" data-act="toast" data-msg="Календарь: метка #бег, 10 недель">календарь</a></span></p>
            <p style="margin:0"><b style="font-weight:500">Препятствие:</b> вечером после работы нет сил. <b style="font-weight:500">Если</b> вечером нет сил — <b style="font-weight:500">то</b> 15 минут лёгкой пробежки вместо интервалов.</p>
            <div class="callout small"><b>Ёмкость:</b> цель требует ≈ 4 ч в неделю; свободно по календарю 5,5 ч. Перегрузки нет.</div>
          </div></section>
        <section><h2 class="t-section"><span class="n">2</span>Следующие шаги</h2>
          <div class="list" style="margin-top:var(--space-3)">
            <div class="row"><input type="checkbox" class="check round" aria-label="Сделано"><span class="title">Выбрать беговые кроссовки (2–3 модели)</span><span class="meta"><span class="chip ctx">@компьютер</span>30 мин</span></div>
            <div class="row"><input type="checkbox" class="check round" aria-label="Сделано"><span class="title">Длинная пробежка 13 км</span><span class="meta"><span class="chip date">сб, 5 дек, 09:00</span></span></div>
            <div class="row"><span class="badge info">предложено</span><span class="title">Записаться на забег 10 км в феврале как контрольную точку</span><button class="btn sm">Принять</button><button class="btn ghost sm">Нет</button></div>
          </div></section>
        <section><h2 class="t-section"><span class="n">3</span>Прогресс</h2>
          <div class="kr" style="margin-top:var(--space-3)"><span>Длинная пробежка, км</span><span class="bar">${progress(57, "warn")}</span><span class="num">12 / 21</span></div>
          <div class="kr"><span>Тренировок в неделю</span><span class="bar">${progress(83)}</span><span class="num">2,5 / 3</span></div>
          <div class="card flat" style="margin-top:var(--space-4)"><div class="between small"><b>Длинная пробежка растёт, но на 1,5 км ниже плана</b><span class="muted">10 недель · пунктир — план</span></div>${spark}<div class="src">Источник: календарь (метка #бег) и ручной ввод голосом.</div></div>
        </section>
        <section><h2 class="t-section"><span class="n">4</span>Рефлексия</h2>
          <div class="stack" style="margin-top:var(--space-3)">
            <div class="small muted">Прошлая неделя · пт, 27 нояб. · 3 мин</div>
            <p style="margin:0"><b style="font-weight:500">Сколько раз сработал план «если–то»?</b> Дважды — вместо пропуска была лёгкая пробежка.</p>
            <p style="margin:0"><b style="font-weight:500">Что мешало?</b> Две поздние встречи в среду.</p>
            <div class="btn-row"><button class="btn primary" data-act="toast" data-msg="Рефлексия откроется в чате: 3 вопроса по WOOP">Начать рефлексию (≈ 3 мин)</button><span class="small muted">следующая — пт, 4 дек</span></div>
          </div></section>
        <section class="x-only"><h2 class="t-section">Напоминания и фреймворк</h2><div class="table-wrap" style="margin-top:var(--space-3)"><table class="data"><thead><tr><th>Когда</th><th>Канал</th><th>Текст</th><th>Реакция</th></tr></thead><tbody>
          <tr><td>чт, 26 нояб., 18:00</td><td>Telegram</td><td class="wrap">«Сегодня интервалы. Если сил нет — 15 минут легко.»</td><td>выполнено</td></tr>
          <tr><td>вт, 24 нояб., 18:00</td><td>приложение</td><td class="wrap">«Тренировка в 18:30.»</td><td>отложено</td></tr></tbody></table></div>
          <pre class="code" style="margin-top:var(--space-3)">framework: woop   review: FREQ=WEEKLY;BYDAY=FR
metrics: [long_run_km (calendar #бег), sessions (manual)]</pre></section>
      </div></div>`;
  };

  R.chat = () => {
    const st = LH.state;
    const ap = st.approval;
    const approval = ap === "done"
      ? `<div class="approval done"><div class="approval-head"><span>✓ Применено в 11:24 · budget.xlsx, 12 ячеек</span><button class="btn ghost sm" data-act="approval-undo">Отменить</button></div></div>`
      : ap === "rejected"
      ? `<div class="approval done"><div class="approval-head"><span>Отклонено · файл не изменён</span><button class="btn ghost sm" data-act="approval-undo">Вернуть</button></div></div>`
      : `<div class="approval" role="group" aria-label="Нужно ваше решение">
        <div class="approval-head"><span>✋ Нужно ваше решение</span><span class="small">Таблицы · <span class="privacy" style="color:inherit"><span class="dot local"></span>на устройстве</span></span></div>
        <div class="approval-body">
          <h4>Изменить budget.xlsx: добавить столбец «Факт Q4»</h4>
          <div class="muted">12 ячеек из q4.csv; формулы итогов пересчитаются. Форматирование не меняется.</div>
          <table class="diff"><thead><tr><th>Ячейка</th><th>Было</th><th>Стало</th></tr></thead><tbody>
            <tr><td>E1</td><td class="muted">—</td><td class="add">Факт Q4</td></tr>
            <tr><td>E2</td><td class="muted">—</td><td class="add">1 240 000</td></tr>
            <tr><td>E3</td><td class="muted">—</td><td class="add">318 500</td></tr>
            <tr><td>E14</td><td class="del">=SUM(D2:D13)</td><td class="add">=SUM(E2:E13)</td></tr></tbody></table>
          <button class="link-btn small" style="margin-top:var(--space-2)" data-act="open-diff">Показать все 12 изменений →</button>
          <div class="rev">↺ Можно отменить: предыдущая версия сохранится.</div>
          <div class="x-only"><pre class="code" style="margin-bottom:var(--space-3)">tool: office.xlsx_edit   rule: «Запись в файлы проекта → спрашивать»
args: {"file":"budget.xlsx","sheet":"Q4","ops":[{"insert_col":"E"},{"fill":"E2:E13","from":"q4.csv#fact"}]}
cli:  lh office apply 7c1e --yes</pre></div>
          <div class="btn-row"><button class="btn primary" data-act="approval-yes">Применить ${kbd("⌘⏎")}</button><select class="input" aria-label="Всегда разрешать"><option>Всегда для этого навыка…</option><option>Всегда в этом проекте</option><option>До конца сессии</option></select><button class="btn ghost" data-act="approval-no">Отклонить ${kbd("Esc")}</button></div>
        </div></div>`;
    const extra = st.chat.map((m) => m.role === "user"
      ? `<div class="msg user">${esc(m.text)}</div>`
      : `<div class="msg agent">${m.thinking ? `<span class="thinking"><span class="dot active"></span>Думаю…</span>` : `<div class="activity"><button aria-expanded="false" data-act="toggle-steps"><span class="chev">▸</span>Искал в памяти · 1 шаг · 0,3 с</button></div><p ${m.streaming ? 'id="stream-p"' : ""}>${esc(m.text)}${m.streaming ? '<span aria-hidden="true">▍</span>' : ""}</p>${m.streaming ? "" : `<div class="msg-meta"><span>${m.stopped ? "Остановлено" : "Использованы факты (1)"}</span><span class="x-only num">gpt-6-luna · 1 120 → ${Math.max(40, m.text.length / 3 | 0)} ток. · 0,001 $</span></div>`}`}</div>`).join("");
    const stepsOpen = st.stepsOpen;
    return `<div class="chat">
      <div class="thread" id="thread"><div class="thread-in">
        <div class="between" style="margin-bottom:var(--space-5)"><div><h1 class="t-section">Отчёт Q4</h1><span class="small muted">проект «Отчёт Q4» · начато сегодня, 11:02</span></div><span class="x-only small muted num">итог треда: 6 840 ток. · 0,011 $</span></div>
        <div class="msg user">Подготовь письмо Анне с планом отчёта Q4 и добавь в budget.xlsx столбец «Факт Q4» из q4.csv.</div>
        <div class="msg agent">
          <div class="activity"><button aria-expanded="${stepsOpen}" data-act="toggle-steps"><span class="chev">▸</span>Искал в памяти · прочитал q4.csv · подготовил правку таблицы — 3 шага, 4,2 с</button>
            ${stepsOpen ? `<div class="steps">
              <div class="step"><b>Искал в памяти</b> «Анна, отчёт Q4» — 3 факта <span class="x-only num">· 120 мс</span><pre class="code x-only">memory_search {"q":"Анна отчёт Q4","k":8} → 3 hits (rrf 0.031, 0.029, 0.017)</pre></div>
              <div class="step"><b>Прочитал файл</b> q4.csv — 12 строк <span class="x-only num">· 40 мс</span><pre class="code x-only">fs.read {"path":"~/Отчёт Q4/q4.csv"} → 12 rows, 4 cols</pre></div>
              <div class="step"><b>Подготовил правку</b> budget.xlsx — ждёт решения <span class="x-only num">· 3,9 с</span></div></div>` : ""}
          </div>
          <p>План письма Анне:</p>
          <ol><li><b>Итоги квартала</b> — выручка 1,24 млн ₽, на 6% выше плана.</li><li><b>Отклонения</b> — расходы на подрядчиков выше на 18%, причина — перенос сроков ремонта офиса.</li><li><b>Риски Q1</b> — два крупных счёта переходят на январь.</li></ol>
          <p>Оформил по ГОСТ, как вы просили. Письмо отправлю после вашей проверки — сначала таблица:</p>
          <div class="msg-meta"><button class="link-btn" data-act="toggle-facts" aria-expanded="${st.factsOpen}">Использованы факты (3) ${st.factsOpen ? "▴" : "▾"}</button><span class="x-only num">gpt-6-luna · 2 310 → 640 ток. · 0,004 $ · 4,2 с · маршрут: облако разрешено для проекта</span></div>
          ${st.factsOpen ? `<div class="facts-pop"><ul style="margin:0;padding-left:18px"><li>Анна Иванова — руководитель, отчёты ждёт по пятницам до 18:00. <span class="src">память, 12 нояб.</span></li><li>В отчётах используйте оформление по ГОСТ 7.32. <span class="src">закреплено</span></li><li>Конец рабочего дня — 18:00. <span class="src">настройки времени</span></li></ul><div class="btn-row" style="margin-top:var(--space-2)"><button class="link-btn small" data-go="memory">Исправить в «Памяти» →</button></div></div>` : ""}
        </div>
        ${approval}
        ${extra}
      </div></div>
      <div class="composer-wrap"><div class="composer">
        <label class="sr-only" for="composer">Сообщение</label>
        <textarea id="composer" rows="2" placeholder="Спросите или поручите… (@ — проект, файл, факт; / — навыки)">${esc(st.draft)}</textarea>
        <div class="composer-bar">
          <span class="privacy s-only"><span class="dot cloud"></span>облако: GPT-6 Luna</span>
          <select class="select-lite x-only" aria-label="Модель"><option>gpt-6-luna · облако</option><option>mistral-nemo · OpenRouter</option><option>qwen3.5:4b · на устройстве</option></select>
          <select class="select-lite" aria-label="Автономия"><option>Спрашивать перед изменениями</option><option>Только чтение</option><option>Разрешать правки файлов</option></select>
          <span class="push"></span>
          <button class="icon-btn" aria-label="Прикрепить файл">${icon("clip")}</button>
          ${st.streaming ? `<button class="btn" data-act="stop">${icon("stop").replace("<svg", '<svg width="12" height="12" style="stroke:currentColor;fill:none;stroke-width:1.5"')} Стоп ${kbd("Esc")}</button>` : `<button class="btn primary" data-act="send" aria-label="Отправить">${icon("send").replace("<svg", '<svg width="14" height="14" style="stroke:currentColor;fill:none;stroke-width:1.8"')} ${kbd("⏎")}</button>`}
        </div></div></div></div>`;
  };

  LH.diffInspector = () => `<div class="inspector-head"><span class="small muted">Дифф · budget.xlsx, лист Q4</span><button class="icon-btn" data-act="close-inspector" aria-label="Закрыть (Esc)">${icon("close")}</button></div>
    <table class="diff"><thead><tr><th>Ячейка</th><th>Было</th><th>Стало</th></tr></thead><tbody>
    ${[["E1", "Факт Q4"], ["E2", "1 240 000"], ["E3", "318 500"], ["E4", "92 000"], ["E5", "410 300"], ["E6", "77 800"], ["E7", "15 400"], ["E8", "204 000"], ["E9", "56 100"], ["E10", "31 900"], ["E11", "8 700"], ["E12", "120 000"]].map(([c, v]) => `<tr><td>${c}</td><td class="muted">—</td><td class="add">${v}</td></tr>`).join("")}
    <tr><td>E14</td><td class="del">=SUM(D2:D13)</td><td class="add">=SUM(E2:E13)</td></tr></tbody></table>
    <p class="small muted">Исходный файл не меняется до «Применить». Предыдущая версия сохранится в истории проекта.</p>`;

  R.memory = () => {
    const st = LH.state;
    const tab = st.memTab;
    const tabs = [["facts", "Факты"], ["proposed", `Предложено (${D.proposed.filter((p) => !st.memResolved[p.id]).length})`], ["history", "История"]];
    let body = "";
    if (tab === "facts") {
      body = `<div class="row-flex" style="margin-bottom:var(--space-4)"><input class="input search" placeholder="Найти факт…" aria-label="Найти факт"><select class="input" aria-label="Область"><option>Все области</option><option>Личное</option><option>Проекты</option></select></div>
      <div class="stack">${D.facts.filter((f) => !st.forgotten.has(f.id)).map((f) => `<article class="card"><div class="between" style="align-items:flex-start"><p class="body-lg" style="margin:0">${f.text}</p>${f.pinned || st.pinned.has(f.id) ? `<span class="badge" title="Закреплён: всегда в контексте">${icon("pin").replace("<svg", '<svg width="12" height="12" style="stroke:currentColor;fill:none;stroke-width:1.5"')} закреплён</span>` : ""}</div>
        <div class="row-flex small muted" style="margin-top:var(--space-2)"><span class="badge outline">${f.scope}</span><span>${f.src}</span><span>действует ${f.valid}</span><span class="x-only num">доверие ${String(f.trust).replace(".", ",")} · id f_${1200 + f.id}${f.inPrompt ? " · в последнем промпте ✓" : ""}</span></div>
        <div class="btn-row" style="margin-top:var(--space-3)"><button class="btn sm">Исправить</button><button class="btn sm ghost" data-act="forget" data-id="${f.id}">Забыть</button><button class="btn sm ghost" data-act="pin" data-id="${f.id}">${f.pinned || st.pinned.has(f.id) ? "Открепить" : "Закрепить"}</button></div></article>`).join("")}</div>`;
    } else if (tab === "proposed") {
      body = `<p class="muted" style="margin-top:0">Агент запоминает только после вашего согласия. Личные факты остаются на устройстве.</p><div class="stack">${D.proposed.map((p) => st.memResolved[p.id] ? `<div class="card"><div class="resolved-line" style="padding:0"><span class="ok">✓ ${st.memResolved[p.id]}</span><span class="muted">— ${p.text}</span></div></div>` : `<article class="card"><p class="body-lg" style="margin:0">${p.text}</p><div class="small muted" style="margin-top:4px">${p.src}</div>
        <div class="btn-row" style="margin-top:var(--space-3)"><button class="btn primary sm" data-act="mem-yes" data-id="${p.id}">Запомнить</button><button class="btn sm">Изменить</button><button class="btn ghost sm" data-act="mem-no" data-id="${p.id}">Не запоминать</button></div></article>`).join("")}</div>`;
    } else {
      body = `<div class="list">${D.history.map(([t, who, what, sha]) => `<div class="row wrap" style="align-items:baseline"><time class="small muted" style="width:120px;flex:none">${t}</time><span class="title" style="white-space:normal"><b style="font-weight:500">${who}:</b> ${what}</span><span class="x-only mono muted">${sha}</span></div>`).join("")}</div>
      <div class="x-only" style="margin-top:var(--space-4)"><pre class="code">git -C backup show 7f02b13 --stat
 facts/personal.jsonl | 2 +-
- "Отчёты по пятницам."
+ "Отчёты по пятницам до 18:00."</pre></div>`;
    }
    return `<div class="screen center">${head("Память", "Что агент знает о вас и ваших проектах. Всё можно исправить или забыть.", `<span class="small muted num x-only">1 214 фактов · индекс 3,1 МБ</span>`)}
      <div class="tabs" role="tablist">${tabs.map(([id, t]) => `<button role="tab" aria-selected="${tab === id}" data-act="mem-tab" data-tab="${id}">${t}</button>`).join("")}</div>${body}</div>`;
  };

  R.settings = () => {
    const st = LH.state;
    const sec = st.setSec;
    const sections = [["general", "Общие"], ["modules", "Модули"], ["reminders", "Цели и напоминания"], ["privacy", "Приватность"], ["models", "Модели"], ["backup", "Память и бэкап"], ["mcp", "MCP"], ["about", "О программе"]];
    const row = (t, d, ctl, cls = "") => `<div class="setting ${cls}"><div class="txt"><b>${t}</b>${d ? `<span>${d}</span>` : ""}</div><div class="ctl">${ctl}</div></div>`;
    const sw = (on, act = "", label = "") => `<input type="checkbox" class="switch" ${on ? "checked" : ""} ${act ? `data-act="${act}"` : ""} aria-label="${label}">`;
    const seg = (opts, cur, act) => `<div class="seg" role="group">${opts.map((o) => `<button aria-pressed="${o === cur}" data-act="${act}" data-v="${o}">${o}</button>`).join("")}</div>`;
    const tonePreview = { "Мягкий": "Если найдётся 15 минут — можно выбрать кроссовки. Без спешки.", "Нейтральный": "Следующий шаг по цели «Полумарафон»: выбрать кроссовки, 30 минут.", "Прямой": "Цель «Полумарафон» стоит 9 дней. Выберите кроссовки сегодня — 30 минут." };
    let body = "";
    if (sec === "general") body = row("Язык интерфейса", "", `<select class="input"><option>Русский</option><option>English</option></select>`) + row("Запускать при входе в систему", "Little Helper работает в фоне и принимает быстрый ввод", sw(true, "", "Запуск при входе")) + row("Быстрый ввод", "Окно поверх всех приложений", `<span class="kbd">⌥</span> <span class="kbd">⇧</span> <span class="kbd">Space</span>`) + row("Режим интерфейса", "Расширенный добавляет модели, расход, трассы и журналы. Ничего не переставляет.", seg(["Простой", "Расширенный"], st.mode === "extended" ? "Расширенный" : "Простой", "set-mode")) + row("Тема", "По умолчанию — как в системе", seg(["Системная", "Светлая", "Тёмная"], st.themeChoice, "set-theme"), "x-only") + row("Плотность списков", "Компактная — строки 28 px вместо 32 px", seg(["Обычная", "Компактная"], st.density === "compact" ? "Компактная" : "Обычная", "set-density"), "x-only");
    if (sec === "modules") body = row("Продуктивность и цели", "Экраны «Сегодня», «Входящие», «Действия», «Цели», утренняя сводка и напоминания. Выключенный модуль не тратит токены; данные сохраняются.", sw(st.prod, "toggle-prod", "Продуктивность и цели")) + row("Документы", "Поиск по вашим файлам и правка таблиц и презентаций с подтверждением", sw(true, "", "Документы")) + row("Telegram", "Быстрый ввод и подтверждения с телефона. Нужен токен бота.", `<button class="btn sm">Подключить</button>`) + `<div class="x-only">${row("Экспериментальные функции", "Голосовой ввод, граф памяти в инспекторе", sw(false, "", "Экспериментальные"))}</div>`;
    if (sec === "reminders") body = row("Тон", "Как агент пишет напоминания", seg(["Мягкий", "Нейтральный", "Прямой"], st.tone, "set-tone")) + `<div class="callout" style="margin:var(--space-3) 0"><span class="small muted">Пример:</span> «${tonePreview[st.tone]}»</div>` + row("Частота", "Сколько раз агент напоминает о цели без движения", seg(["Редко", "Обычно", "Часто"], st.freq, "set-freq")) + row("Тихие часы", "В это время только срочное", `<span class="num">22:00 – 08:00</span>`) + row("Не больше в день", "", `<select class="input"><option>3 напоминания</option><option>5</option><option>без лимита</option></select>`) + row("Каналы", "", `<span class="small">Приложение · Telegram</span>`) + `<div class="x-only">${row("Правила по целям", "У «Полумарафона» своё: мягко, раз в неделю", `<button class="btn sm">Настроить</button>`)}</div>`;
    if (sec === "privacy") body = row("Что уходит в облако", "Только сообщения проектов, где облако разрешено. Личные цели и факты — на устройстве.", `<button class="btn sm">Подробнее</button>`) + row("Проекты только на устройстве", "Квартира, Здоровье", `<button class="btn sm">Изменить</button>`) + `<div class="x-only">${row("Журнал запросов к моделям", "Хранить 30 дней", sw(true, "", "Журнал"))}</div>`;
    if (sec === "models") body = `<div class="s-only">${row("Модель", "Little Helper выбирает сам: быстрые задачи — быстрая модель, личные данные — на устройстве", `<select class="input"><option>Автоматически</option></select>`)}</div><div class="x-only">${row("ChatGPT (вход по аккаунту)", "gpt-6-luna · по умолчанию", '<span class="badge success">подключено</span>')}${row("OpenRouter", "ключ в Связке ключей", '<span class="badge success">ключ есть</span>')}${row("Ollama (на устройстве)", "не установлено", '<button class="btn sm">Настроить</button>')}${row("Лимит расхода", "Месяц: 4,12 $ из 10 $", `<div style="width:140px">${progress(41)}</div>`)}<button class="link-btn" data-go="models">Модели и расход →</button></div>`;
    if (sec === "backup") body = row("Бэкап в git", "Последний: сегодня, 08:00 · 1 214 фактов", sw(true, "", "Бэкап")) + row("Восстановить", "Из локальной копии или удалённого репозитория", `<button class="btn sm">Восстановить…</button>`) + `<div class="x-only">${row("Удалённый репозиторий", "не задан", `<button class="btn sm">Задать</button>`)}${row("Переиндексировать память", "Индекс 3,1 МБ · 12 с", `<button class="btn sm" data-go="memdebug">Открыть отладку</button>`)}</div>`;
    if (sec === "mcp") body = row("Память как MCP-сервер", "Другие ассистенты (Claude, Cursor, Codex) могут искать в вашей памяти — только чтение", sw(true, "", "MCP-сервер")) + row("Подключённые клиенты", "Claude Desktop · Cursor · Codex CLI", `<button class="btn sm">Установить в клиент…</button>`) + `<div class="x-only">${row("Журнал запросов", "142 запроса за 7 дней", `<button class="btn sm" data-go="mcplog">Открыть журнал</button>`)}</div>`;
    if (sec === "about") body = row("Версия", "0.3.0-dev · обновлений нет", "") + `<div class="x-only">${row("Служба lhd", "работает · 127.0.0.1:7417 · 2 ч 14 мин", '<span class="badge success">ok</span>')}${row("Логи", '<span class="mono">~/Library/Logs/Little Helper</span>', `<button class="btn sm">Показать</button>`)}</div>`;
    return `<div class="settings"><nav class="settings-nav" aria-label="Разделы настроек">${sections.map(([id, t]) => `<button class="nav-item" ${sec === id ? 'aria-current="page"' : ""} data-act="set-sec" data-sec="${id}"><span class="label">${t}</span></button>`).join("")}</nav>
      <div class="settings-body"><h1 class="t-title" style="margin-bottom:var(--space-4)">${sections.find((s) => s[0] === sec)[1]}</h1>${body}</div></div>`;
  };

  R.quick = () => {
    const st = LH.state;
    const q = st.quick;
    return `<div class="desktop"><div class="caption-top small">Окно быстрого ввода поверх любого приложения (${kbd("⌥")} ${kbd("⇧")} ${kbd("Space")}). Попробуйте: Enter — во «Входящие», ⌘Enter — спросить.</div>
      <div class="quick" role="dialog" aria-label="Быстрый ввод">
        <div class="q-input">${icon("quick").replace("<svg", '<svg width="18" height="18" style="stroke:var(--text-secondary);fill:none;stroke-width:1.5"')}<input id="quick-input" value="${esc(q.text)}" placeholder="Запишите мысль или спросите…" aria-label="Текст"></div>
        ${q.text && /завтра|пятниц|утр/.test(q.text) ? `<div class="q-body x-only"><div class="row" style="margin:0"><span class="chip date">завтра утром → ср, 2 дек, 09:00</span><span class="small muted">разобрано правилами, без модели · 3 мс</span></div></div>` : ""}
        ${q.answer ? `<div class="q-answer">${esc(q.answer)}</div>` : ""}
        ${q.toast ? `<span class="badge success q-toast">✓ Во входящих</span>` : ""}
        <div class="foot"><span class="privacy"><span class="dot local"></span>${q.answer ? 'ответ: облако, GPT-6 Luna' : 'захват — на устройстве'}</span><span class="push"></span><span>${kbd("⏎")} Во входящие</span><span>${kbd("⌘⏎")} Спросить</span><span>${kbd("Esc")} Закрыть</span></div>
      </div></div>`;
  };

  // ---------- extended screens ----------
  const runs = [
    ["11:24:08", "Чат", "Отчёт Q4: правка budget.xlsx", "awaiting", "4,2 с", "2 950", "0,004"],
    ["11:02:51", "Чат", "Отчёт Q4: первый вопрос", "ok", "2,8 с", "1 810", "0,003"],
    ["09:12:30", "Входящие", "Разбор 3 элементов", "ok", "3,1 с", "1 101", "0,002"],
    ["08:00:00", "Планировщик", "Утренняя сводка", "ok", "6,4 с", "1 240", "0,002"],
    ["08:00:12", "Бэкап", "git commit 51be077", "ok", "0,8 с", "—", "—"],
    ["07:41:05", "Telegram", "Захват: «посмотреть кроссовки…»", "ok", "0,1 с", "—", "—"],
    ["02:00:00", "Планировщик", "Переиндексация памяти", "error", "12,0 с", "—", "—"],
  ];
  const stDot = { ok: '<span class="dot ok"></span>Готово', awaiting: '<span class="dot warn"></span>Нужно решение', error: '<span class="dot err"></span>Ошибка', active: '<span class="dot active"></span>Работаю…' };
  R.activity = () => `<div class="screen wide">${head("Активность", "Все запуски агента и фоновых задач за сегодня", `<select class="input"><option>Все источники</option><option>Чат</option><option>Планировщик</option><option>Telegram</option><option>MCP</option></select><select class="input"><option>Сегодня</option><option>7 дней</option></select>`)}
    <div class="table-wrap"><table class="data"><thead><tr><th>Время</th><th>Источник</th><th>Что</th><th>Статус</th><th class="r">Длительность</th><th class="r">Токены</th><th class="r">$</th></tr></thead><tbody>
    ${runs.map((r, i) => `<tr class="click ${LH.state.selRun === i ? "selected" : ""}" data-act="open-run" data-id="${i}"><td class="num">${r[0]}</td><td>${r[1]}</td><td>${r[2]}</td><td><span class="row-flex" style="gap:6px">${stDot[r[3]]}</span></td><td class="r">${r[4]}</td><td class="r">${r[5]}</td><td class="r">${r[6]}</td></tr>`).join("")}
    </tbody></table></div><p class="small muted" style="margin-top:var(--space-3)">Клик по строке — трасса шагов справа. Ошибка в 02:00 — индекс был занят; повтор прошёл в 02:05.</p></div>`;

  LH.runInspector = (i) => `<div class="inspector-head"><span class="small muted">Трасса · ${runs[i][0]}</span><button class="icon-btn" data-act="close-inspector" aria-label="Закрыть (Esc)">${icon("close")}</button></div>
    <h2 class="t-section" style="margin-bottom:var(--space-3)">${runs[i][2]}</h2>
    <dl class="kv"><dt>Модель</dt><dd>gpt-6-luna (облако)</dd><dt>Почему</dt><dd>проект разрешает облако; задача «правка файла»</dd><dt>Токены</dt><dd class="num">2 310 → 640</dd><dt>Стоимость</dt><dd class="num">0,004 $</dd><dt>Событие</dt><dd class="mono">ev_01JF8…3QK</dd></dl>
    <hr class="divider"><div class="steps" style="margin-left:0">
      <div class="step"><b>memory_context</b> 3 факта, 212 ток. <span class="num">· 18 мс</span></div>
      <div class="step"><b>memory_search</b> <span class="num">· 120 мс</span><pre class="code">{"q":"Анна отчёт Q4","k":8}</pre></div>
      <div class="step"><b>fs.read</b> q4.csv <span class="num">· 40 мс</span></div>
      <div class="step"><b>office.xlsx_edit</b> → ждёт подтверждения <span class="num">· 3,9 с</span><pre class="code">{"approval":"pending","rule":"write.project_files"}</pre></div></div>
    <button class="btn sm" style="margin-top:var(--space-4)" data-act="toast" data-msg="Скопировано: lh trace ev_01JF8…3QK --json">Скопировать CLI</button>`;

  R.models = () => {
    const days = [0.12, 0.31, 0.08, 0.22, 0.45, 0.05, 0.02, 0.18, 0.29, 0.36, 0.14, 0.27, 0.33, 0.41];
    const mx = Math.max(...days);
    const labels = ["18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30", "1"];
    return `<div class="screen wide">${head("Модели и расход", "Кто отвечает, по какому правилу и сколько это стоит")}
    <div class="grid3">
      <div class="card"><div class="between"><b>ChatGPT</b><span class="badge success">подключено</span></div><div class="small muted" style="margin-top:4px">Вход по аккаунту · gpt-6-luna · по умолчанию</div></div>
      <div class="card"><div class="between"><b>OpenRouter</b><span class="badge success">ключ есть</span></div><div class="small muted" style="margin-top:4px">mistral-nemo · запасной маршрут</div></div>
      <div class="card"><div class="between"><b>На устройстве</b><span class="badge">не настроено</span></div><div class="small muted" style="margin-top:4px">Ollama не найдена · нужна для проектов «только на устройстве»</div></div>
    </div>
    <div class="grid2 section">
      <div class="card"><div class="between"><h2 class="t-section">Расход за 14 дней: 3,23 $</h2><span class="small muted">лимит месяца 10 $ · израсходовано 41%</span></div>
        <div class="bars" role="img" aria-label="Расход по дням, максимум 0,45 $ 22 ноября, сегодня 0,41 $">${days.map((d, i) => `<div class="b ${i === days.length - 1 ? "today" : ""}"><i style="height:${(d / mx) * 100}%"></i><span>${labels[i]}</span></div>`).join("")}</div>
        <div class="small muted" style="margin-top:var(--space-2)">Сегодня 0,41 $ — выделено синим.</div></div>
      <div class="card"><h2 class="t-section" style="margin-bottom:var(--space-3)">Правила маршрута</h2><ol style="margin:0;padding-left:20px" class="stack">
        <li>Проект «только на устройстве» → локальная модель; если её нет — <b>спросить</b>, не отправлять в облако.</li>
        <li>Разбор входящих, даты → <span class="mono">gpt-6-luna</span>.</li>
        <li>Ошибка или лимит провайдера → <span class="mono">openrouter/mistral-nemo</span>.</li>
        <li>Лимит месяца исчерпан → только локальная модель, с уведомлением.</li></ol></div>
    </div>
    <div class="section table-wrap"><table class="data"><thead><tr><th>Модель</th><th class="r">Запросов</th><th class="r">Токены вход</th><th class="r">Токены выход</th><th class="r">$ за 14 дней</th><th class="r">p50 ответа</th></tr></thead><tbody>
      <tr><td>gpt-6-luna</td><td class="r">412</td><td class="r"><b>1 204 300</b></td><td class="r">211 800</td><td class="r"><b>2,87</b></td><td class="r">1,9 с</td></tr>
      <tr><td>mistral-nemo</td><td class="r">38</td><td class="r">96 100</td><td class="r">18 400</td><td class="r">0,36</td><td class="r">1,2 с</td></tr>
      <tr><td>правила (без модели)</td><td class="r"><b>1 930</b></td><td class="r">—</td><td class="r">—</td><td class="r">0</td><td class="r"><b>3 мс</b></td></tr></tbody></table></div></div>`;
  };

  R.permissions = () => {
    const cats = [["Чтение файлов проекта", "Разрешено", "Разрешено", "Разрешено"], ["Запись в файлы", "Спрашивать", "Спрашивать", "Разрешено"], ["Письма и сообщения", "Спрашивать", "Спрашивать", "Спрашивать"], ["Календарь: создать событие", "Спрашивать", "Спрашивать", "Разрешено"], ["Команды терминала", "Запрещено", "Спрашивать", "Спрашивать"], ["Сеть (веб-поиск, загрузки)", "Спрашивать", "Разрешено", "Разрешено"], ["Запись в память", "Спрашивать", "Спрашивать", "Разрешено"]];
    const cell = (v) => `<td><span class="badge ${v === "Разрешено" ? "success" : v === "Запрещено" ? "danger" : "warning"}">${v}</span></td>`;
    return `<div class="screen wide">${head("Разрешения", "Что агент делает сам, а о чём спрашивает. Подтверждения не скрываются сменой режима — только этими правилами.")}
    <div class="row-flex" style="margin-bottom:var(--space-4)"><span>Профиль по умолчанию:</span><div class="seg">${["Осторожный", "Обычный", "Свободный"].map((p) => `<button aria-pressed="${p === "Обычный"}">${p}</button>`).join("")}</div></div>
    <div class="table-wrap"><table class="data"><thead><tr><th>Категория действий</th><th>Осторожный</th><th>Обычный</th><th>Свободный</th></tr></thead><tbody>${cats.map((c) => `<tr><td>${c[0]}</td>${cell(c[1])}${cell(c[2])}${cell(c[3])}</tr>`).join("")}</tbody></table></div>
    <div class="grid2 section">
      <div class="card"><h2 class="t-section" style="margin-bottom:var(--space-2)">Всегда разрешено</h2><div class="list">
        <div class="row"><span class="title">Таблицы: правка файлов в проекте «Отчёт Q4»</span><span class="meta">с 28 нояб.</span><button class="btn sm ghost">Отозвать</button></div>
        <div class="row"><span class="title">Календарь: блоки «фокус» на этой неделе</span><span class="meta">до 6 дек</span><button class="btn sm ghost">Отозвать</button></div></div></div>
      <div class="card"><h2 class="t-section" style="margin-bottom:var(--space-2)">Запрещено всегда</h2><pre class="code">rm -rf *
git push --force*
curl * | sh</pre><p class="small muted" style="margin-bottom:0">Запрет важнее любого разрешения.</p></div></div></div>`;
  };

  R.mcplog = () => {
    const rows = [["11:18:44", "Claude Desktop", "memory_search", "«стиль писем Анне»", 3, "42 мс"], ["11:05:02", "Cursor", "memory_search", "«ГОСТ оформление отчёта»", 1, "38 мс"], ["10:51:17", "Codex CLI", "memory_get", "f_1203", 1, "4 мс"], ["10:12:40", "Claude Desktop", "memory_search", "«проект квартира подрядчик»", 2, "51 мс"], ["09:58:03", "Cursor", "memory_search", "«размер кроссовок»", 0, "36 мс"]];
    return `<div class="screen wide">${head("Журнал MCP", "Внешние ассистенты читают вашу память через <span class='mono'>lh mcp serve</span>. Только чтение; личные факты «только на устройстве» не отдаются.", '<span class="badge success">сервер работает · 3 клиента</span>')}
    <div class="table-wrap"><table class="data"><thead><tr><th>Время</th><th>Клиент</th><th>Метод</th><th>Запрос</th><th class="r">Результатов</th><th class="r">Время ответа</th></tr></thead><tbody>${rows.map((r) => `<tr class="click" data-act="toast" data-msg="Ответ: ${r[4]} факт(а) · JSON в инспекторе в следующей версии"><td class="num">${r[0]}</td><td>${r[1]}</td><td class="mono">${r[2]}</td><td>${r[3]}</td><td class="r">${r[4]}</td><td class="r">${r[5]}</td></tr>`).join("")}</tbody></table></div>
    <div class="section"><h2 class="t-section">Последний ответ</h2><pre class="code" style="margin-top:var(--space-2)">← memory_search {"query":"стиль писем Анне","limit":5}
→ [{"id":"f_1201","text":"Анна Иванова — руководитель, отчёты ждёт по пятницам до 18:00.","scope":"project:otchet-q4"},
   {"id":"f_1213","text":"Предпочитаете короткие письма без вступлений.","scope":"personal"}, …]</pre></div></div>`;
  };

  R.memdebug = () => `<div class="screen wide">${head("Отладка памяти", "Почему агент нашёл именно эти факты", '<button class="btn" data-act="toast" data-msg="Переиндексация запущена · ≈ 12 с">Переиндексировать</button>')}
    <div class="row-flex" style="margin-bottom:var(--space-5)"><input class="input search" value="отчет анне" aria-label="Запрос"><span class="small muted">основы: <span class="mono">отчет→отчёт, анне→анн</span> · сущность: Анна Иванова</span></div>
    <div class="table-wrap"><table class="data"><thead><tr><th>#</th><th>Факт</th><th class="r">Текст (ранг)</th><th class="r">Сущности (ранг)</th><th class="r">RRF</th><th>Совпадения</th></tr></thead><tbody>
      <tr><td>1</td><td class="wrap">Анна Иванова — руководитель, отчёты ждёт по пятницам до 18:00.</td><td class="r"><b>1</b></td><td class="r"><b>1</b></td><td class="r"><b>0,0328</b></td><td><span class="chip ctx">отчёт*</span> <span class="chip ctx">анн*</span></td></tr>
      <tr><td>2</td><td class="wrap">В отчётах используйте оформление по ГОСТ 7.32.</td><td class="r">2</td><td class="r">—</td><td class="r">0,0161</td><td><span class="chip ctx">отчёт*</span></td></tr>
      <tr><td>3</td><td class="wrap">Созвоны с Анной обычно в 15:00 по вторникам. <span class="badge">предложено</span></td><td class="r">4</td><td class="r">2</td><td class="r">0,0318</td><td><span class="chip ctx">анн*</span></td></tr></tbody></table></div>
    <div class="grid3 section"><div class="card"><div class="small muted">Фактов в индексе</div><div class="t-title num">1 214</div></div><div class="card"><div class="small muted">Поиск, p95 (100 тыс. фактов)</div><div class="t-title num">58,8 мс</div></div><div class="card"><div class="small muted">Индекс на диске</div><div class="t-title num">3,1 МБ</div></div></div></div>`;

  R.design = () => {
    const roles = [["bg-app", "Фон окна"], ["bg-sidebar", "Боковая панель"], ["bg-surface", "Карточки, поле ввода"], ["bg-raised", "Палитра, меню"], ["bg-hover", "Наведение"], ["bg-selected", "Выделение"], ["border-subtle", "Разделители"], ["border-control", "Поля, кнопки"], ["text-primary", "Текст"], ["text-secondary", "Вторичный текст"], ["accent-solid", "Главная кнопка"], ["accent-text", "Ссылки"], ["status-success-solid", "Успех, на устройстве"], ["status-warning-solid", "Нужно решение"], ["status-danger-solid", "Ошибка"], ["focus-ring", "Фокус"]];
    const type = [["display", "Сегодня"], ["title", "Заголовок экрана"], ["title-sm", "Заголовок секции"], ["body-lg", "Текст сообщения в чате и карточки памяти"], ["body", "Строка списка, настройки, боковая панель"], ["small", "Метаданные, время 11:20"], ["caption", "БЕЙДЖ · строка состояния"]];
    return `<div class="screen wide">${head("Дизайн-система", "Токены в <span class='mono'>docs/design/tokens/tokens.json</span> (DTCG) → <span class='mono'>tokens.css</span>. Переключите тему над окном — роли те же.")}
    <h2 class="t-section" style="margin-bottom:var(--space-3)">Цвет: роли, а не оттенки</h2>
    <div class="swatches">${roles.map(([v, l]) => `<div class="swatch"><i style="background:var(--${v})"></i><div>${l}<br><code>--${v}</code></div></div>`).join("")}</div>
    <div class="grid2 section">
      <div class="card"><h2 class="t-section" style="margin-bottom:var(--space-3)">Шрифт: системный SF, 7 размеров</h2>${type.map(([t, s]) => `<div class="between" style="padding:4px 0;border-bottom:1px solid var(--border-subtle)"><span style="font-size:var(--text-${t}-size);line-height:var(--text-${t}-line);font-weight:var(--text-${t}-weight);letter-spacing:var(--text-${t}-tracking)">${s}</span><code class="mono muted">${t}</code></div>`).join("")}</div>
      <div class="card"><h2 class="t-section" style="margin-bottom:var(--space-3)">Состояния агента — одинаковые везде</h2><div class="list">
        <div class="row"><span class="dot"></span><span class="title">Принято</span><span class="meta">pending</span></div>
        <div class="row"><span class="dot active"></span><span class="title">Работаю…</span><span class="meta">active</span></div>
        <div class="row"><span class="dot warn"></span><span class="title">Нужно ваше решение</span><span class="meta">awaitingInput</span></div>
        <div class="row"><span class="dot err"></span><span class="title">Ошибка <button class="link-btn">Повторить</button></span><span class="meta">error</span></div>
        <div class="row"><span style="width:8px"></span><span class="title">Готово — без индикатора</span><span class="meta">complete</span></div>
        <div class="row"><span class="dot"></span><span class="title">Не отвечает — проверьте lhd</span><span class="meta">stale</span></div></div></div>
    </div>
    <div class="grid2 section">
      <div class="card"><h2 class="t-section" style="margin-bottom:var(--space-3)">Кнопки и поля · высота 28 px</h2>
        <div class="btn-row"><button class="btn primary">Главное действие</button><button class="btn">Обычная</button><button class="btn ghost">Тихая</button><button class="btn danger">Забыть</button><button class="btn sm">Маленькая 24</button></div>
        <div class="row-flex" style="margin-top:var(--space-4)"><input class="input" placeholder="Поле ввода"><input type="checkbox" class="switch" checked aria-label="Переключатель"><input type="checkbox" class="check round" checked aria-label="Задача"><div class="seg"><button aria-pressed="true">Один</button><button aria-pressed="false">Два</button></div></div>
        <div class="row-flex" style="margin-top:var(--space-4)"><span class="badge">нейтральный</span><span class="badge success">в графике</span><span class="badge warning">отстаёт</span><span class="badge danger">ошибка</span><span class="badge info">предложено</span><span class="chip ctx">@компьютер</span><span class="chip date">пт, 4 дек, 18:00</span>${kbd("⌘K")}</div>
        <div class="row-flex" style="margin-top:var(--space-4)"><span class="privacy"><span class="dot local"></span>на устройстве</span><span class="privacy"><span class="dot cloud"></span>облако: GPT-6 Luna</span></div></div>
      <div class="card"><h2 class="t-section" style="margin-bottom:var(--space-3)">Отступы, радиусы, высота</h2>
        <div class="row-flex" style="align-items:flex-end">${[2, 4, 8, 12, 16, 20, 24, 32, 48].map((s) => `<div style="text-align:center"><div style="width:${s}px;height:${s}px;background:var(--accent-subtle-border);border-radius:2px;margin:0 auto 4px"></div><span class="small muted num">${s}</span></div>`).join("")}</div>
        <div class="row-flex" style="margin-top:var(--space-5)">${["xs", "sm", "md", "lg"].map((r) => `<div style="text-align:center"><div style="width:48px;height:36px;border:1px solid var(--border-strong);border-radius:var(--radius-${r});margin-bottom:4px"></div><span class="small muted">${r}</span></div>`).join("")}</div>
        <div class="row-flex" style="margin-top:var(--space-5)">${[1, 2, 3].map((e) => `<div style="width:88px;height:48px;border-radius:var(--radius-md);background:var(--bg-raised);border:1px solid var(--border-subtle);box-shadow:var(--shadow-${e});display:grid;place-items:center" class="small muted">уровень ${e}</div>`).join("")}</div>
        <p class="small muted" style="margin-bottom:0">Контраст всех текстовых ролей ≥ 4,5:1 в обеих темах — проверяется скриптом сборки токенов.</p></div>
    </div></div>`;
  };
})();
