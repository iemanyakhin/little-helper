/* Little Helper prototypes v1 — shell, navigation, ⌘K palette, modes, theme, fake interactions. */
(function () {
  "use strict";
  const LH = window.LH;
  const root = document.documentElement;
  const $ = (s, el = document) => el.querySelector(s);
  const esc = LH.esc;
  const icon = LH.icon;
  const isMac = /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);

  // ---------- state ----------
  let saved = {};
  try { saved = JSON.parse(localStorage.getItem("lh-proto") || "{}"); } catch (e) { saved = {}; }
  const S = (LH.state = {
    screen: document.body.dataset.screen || "today",
    mode: saved.mode || "simple",
    themeChoice: saved.themeChoice || "Системная",
    density: saved.density || "normal",
    prod: saved.prod !== undefined ? saved.prod : true,
    sidebar: true,
    inspector: null,
    done: new Set(),
    resolved: {},
    editing: null,
    ctxFilter: "Все",
    sel: null,
    selRun: null,
    approval: "pending",
    stepsOpen: false,
    factsOpen: false,
    chat: [],
    draft: "Когда лучше отправить письмо Анне?",
    streaming: false,
    memTab: "facts",
    memResolved: {},
    forgotten: new Set(),
    pinned: new Set(),
    setSec: "general",
    tone: "Нейтральный",
    freq: "Обычно",
    quick: { text: "позвонить в клинику завтра утром", answer: "", toast: false },
  });
  const fromHash = location.hash.slice(1);
  if (fromHash && LH.screen(fromHash)) S.screen = fromHash;
  function persist() {
    try { localStorage.setItem("lh-proto", JSON.stringify({ mode: S.mode, themeChoice: S.themeChoice, density: S.density, prod: S.prod })); } catch (e) { /* sandboxed frame */ }
  }
  // "System" theme: inside Lor's artifact frame follow the host's --background; elsewhere the OS setting.
  function hostDark() {
    const probe = document.createElement("i");
    probe.style.cssText = "position:absolute;visibility:hidden;color:var(--background, rgb(1, 2, 3))";
    document.documentElement.appendChild(probe);
    const m = getComputedStyle(probe).color.match(/[\d.]+/g);
    probe.remove();
    if (!m || (m[0] === "1" && m[1] === "2" && m[2] === "3")) return null; // no host theme
    const [r, g, b] = m.map(Number);
    return 0.2126 * r + 0.7152 * g + 0.0722 * b < 128;
  }
  const sysDark = () => { const h = hostDark(); return h !== null ? h : !!(window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches); };
  const effectiveTheme = () => (S.themeChoice === "Тёмная" ? "dark" : S.themeChoice === "Светлая" ? "light" : sysDark() ? "dark" : "light");

  // ---------- shell ----------
  const prodIds = ["today", "inbox", "next", "goals", "goal"];
  function navItem(s) {
    const counts = { inbox: S.prod ? `<span class="count num">${LH.data.inbox.filter((i) => !S.resolved[i.id]).length || ""}</span>` : "", chat: S.approval === "pending" ? '<span class="count attn" title="Нужно ваше решение">1</span>' : "" };
    const cur = S.screen === s.id || (s.id === "goals" && S.screen === "goal");
    return `<button class="nav-item ${prodIds.includes(s.id) ? "prod-only" : ""}" data-go="${s.id}" ${cur ? 'aria-current="page"' : ""} title="${s.title}${s.key ? ` (⌘${s.key})` : ""}">${icon(s.icon)}<span class="label">${s.title}</span>${counts[s.id] || ""}</button>`;
  }
  function sidebarHTML() {
    const by = (g) => LH.screens.filter((s) => s.nav === g).map(navItem).join("");
    return `${by("prod")}<div class="nav-sep prod-only"></div>${by("core")}
      <div class="x-only"><div class="nav-group caption muted">Расширенные</div>${by("ext")}</div>
      <div class="grow"></div>${by("bottom")}`;
  }
  function shell() {
    const opts = (filter) => LH.screens.filter(filter).map((s) => `<option value="${s.id}">${s.title}</option>`).join("");
    document.body.innerHTML = `
      <header class="proto-bar">
        <h1>Little Helper — прототипы интерфейса v1</h1>
        <label>Экран <select id="proto-screen" aria-label="Экран">
          <optgroup label="Прототип">${opts((s) => ["overview", "design"].includes(s.id))}</optgroup>
          <optgroup label="Экраны">${opts((s) => s.nav !== "ext" && !["overview", "design"].includes(s.id))}</optgroup>
          <optgroup label="Только Расширенный режим">${opts((s) => s.nav === "ext")}</optgroup></select></label>
        <span class="spacer"></span>
        <div class="seg" role="group" aria-label="Режим"><button data-act="set-mode" data-v="Простой">Простой</button><button data-act="set-mode" data-v="Расширенный">Расширенный</button></div>
        <div class="seg" role="group" aria-label="Тема"><button data-act="set-theme" data-v="Светлая">Светлая</button><button data-act="set-theme" data-v="Тёмная">Тёмная</button></div>
        <button class="btn" data-act="palette">${isMac ? "⌘K" : "Ctrl K"} Команды</button>
      </header>
      <div class="window" id="win">
        <div class="titlebar">
          <div class="row-flex" style="gap:12px"><div class="lights" aria-hidden="true"><i></i><i></i><i></i></div><button class="icon-btn" data-act="toggle-sidebar" aria-label="Скрыть боковую панель (⌘\\)">${icon("sidebar")}</button></div>
          <button class="searchbtn" data-act="palette">${icon("memdebug").replace("<svg", '<svg width="14" height="14" style="stroke:currentColor;fill:none;stroke-width:1.5"')}<span>Поиск и команды</span><span class="kbd">⌘K</span></button>
          <div class="right" id="tb-right"></div>
        </div>
        <div class="main"><nav class="sidebar" id="sidebar" aria-label="Разделы"></nav><main class="content" id="content" tabindex="-1"></main><aside class="inspector" id="inspector" aria-label="Инспектор"><div class="in" id="inspector-in"></div></aside></div>
        <div class="statusbar x-only"><span class="row-flex" style="gap:6px"><span class="dot ok"></span>lhd работает</span><span>gpt-6-luna</span><span>2 фоновые задачи</span><span>сегодня 0,41 $</span><span class="push">память: 1 214 фактов · бэкап 08:00</span></div>
        <div class="scrim" id="scrim" data-act="close-palette"></div>
        <div class="palette" id="palette" role="dialog" aria-label="Командная палитра"><input id="pal-input" placeholder="Команда, экран или вопрос агенту…" aria-label="Поиск команд" autocomplete="off"><div class="results" id="pal-results" role="listbox"></div>
          <div class="foot"><span>↑↓ выбрать</span><span>⏎ выполнить</span><span>Esc закрыть</span><span class="push">ищет и в английской раскладке</span></div></div>
        <div class="toast" id="toast" role="status" aria-live="polite"></div>
      </div>`;
  }

  function applyRoot() {
    root.dataset.mode = S.mode;
    root.dataset.prod = S.prod ? "on" : "off";
    root.dataset.density = S.mode === "extended" ? S.density : "normal";
    root.dataset.sidebar = S.sidebar ? "shown" : "hidden";
    root.dataset.theme = effectiveTheme();
    document.querySelectorAll('.proto-bar [data-act="set-mode"]').forEach((b) => b.setAttribute("aria-pressed", String((b.dataset.v === "Расширенный") === (S.mode === "extended"))));
    const eff = effectiveTheme();
    document.querySelectorAll('.proto-bar [data-act="set-theme"]').forEach((b) => b.setAttribute("aria-pressed", String((b.dataset.v === "Тёмная") === (eff === "dark"))));
  }

  function render() {
    applyRoot();
    const win = $("#win");
    win.classList.toggle("bare", S.screen === "quick");
    $("#sidebar").innerHTML = sidebarHTML();
    const pending = S.approval === "pending";
    $("#tb-right").innerHTML = `${pending ? '<button class="badge warning" data-go="chat" style="border:0">Нужно решение · 1</button>' : ""}<span class="privacy"><span class="dot cloud"></span>облако разрешено</span>`;
    const content = $("#content");
    const prevScroll = content.scrollTop;
    content.innerHTML = LH.render[S.screen]();
    content.scrollTop = prevScroll;
    $("#proto-screen").value = S.screen;
    const ins = $("#inspector");
    if (S.inspector) {
      ins.classList.add("open");
      $("#inspector-in").innerHTML = S.inspector.kind === "task" ? LH.taskInspector(S.inspector.id) : S.inspector.kind === "diff" ? LH.diffInspector() : LH.runInspector(S.inspector.id);
    } else ins.classList.remove("open");
    if (S.screen === "chat") {
      const th = $("#thread");
      if (th && S.chatAtBottom !== false) th.scrollTop = th.scrollHeight;
      const ta = $("#composer");
      if (ta) {
        ta.addEventListener("input", () => (S.draft = ta.value));
        th && th.addEventListener("scroll", () => (S.chatAtBottom = th.scrollTop + th.clientHeight >= th.scrollHeight - 24));
      }
    }
    if (S.screen === "quick") {
      const qi = $("#quick-input");
      if (qi) {
        qi.addEventListener("input", () => { const had = /завтра|пятниц|утр/.test(S.quick.text); S.quick.text = qi.value; S.quick.toast = false; if (had !== /завтра|пятниц|утр/.test(qi.value)) { render(); const n = $("#quick-input"); n.focus(); n.setSelectionRange(n.value.length, n.value.length); } });
      }
    }
  }

  function go(id) {
    if (!LH.screen(id)) return;
    if (!S.prod && prodIds.includes(id)) { toast("Модуль «Продуктивность и цели» выключен — включите в Настройках → Модули"); return; }
    const changed = S.screen !== id;
    S.screen = id;
    if (changed) { S.inspector = null; S.sel = null; S.selRun = null; $("#content").scrollTop = 0; S.chatAtBottom = true; }
    render();
    if (changed) {
      $("#content").scrollTop = 0;
      if (id === "quick") { const qi = $("#quick-input"); qi && qi.focus(); }
      else $("#content").focus({ preventScroll: true });
    }
  }
  LH.go = go;

  let toastTimer;
  function toast(msg) {
    const t = $("#toast");
    t.textContent = msg;
    t.classList.add("show");
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => t.classList.remove("show"), 2600);
  }

  // ---------- chat streaming (fake) ----------
  const ANSWER = "Лучше отправить письмо Анне сегодня до 14:00: созвон в 15:00, и у неё будет час, чтобы прочитать план. Могу поставить отправку на 13:30 — перед отправкой покажу письмо целиком и спрошу подтверждение.";
  let streamTimer = null;
  function send(text) {
    text = (text || "").trim();
    if (!text || S.streaming) return;
    S.chat.push({ role: "user", text });
    const m = { role: "agent", text: "", thinking: true, streaming: true };
    S.chat.push(m);
    S.draft = "";
    S.streaming = true;
    S.chatAtBottom = true;
    if (S.screen !== "chat") go("chat"); else render();
    const words = ANSWER.split(/(\s+)/);
    let i = 0;
    streamTimer = setTimeout(function tick() {
      m.thinking = false;
      if (i === 0) render();
      m.text += words[i++] || "";
      const p = $("#stream-p");
      if (p) { p.innerHTML = esc(m.text) + '<span aria-hidden="true">▍</span>'; const th = $("#thread"); if (th && S.chatAtBottom !== false) th.scrollTop = th.scrollHeight; }
      if (i < words.length) streamTimer = setTimeout(tick, 45);
      else finish(false);
    }, 700);
  }
  function finish(stopped) {
    clearTimeout(streamTimer);
    const m = S.chat[S.chat.length - 1];
    if (m) { m.streaming = false; m.thinking = false; m.stopped = stopped; if (stopped && !m.text) m.text = "…"; }
    S.streaming = false;
    if (S.screen === "chat") render();
  }

  // ---------- quick ask (fake) ----------
  function quickCapture(ask) {
    const q = S.quick;
    if (!q.text.trim()) return;
    if (ask) { q.answer = "Клиника работает с 08:00 до 13:00 — позвонить завтра утром успеете. Записал напоминание на ср, 2 дек, 09:00."; q.toast = false; }
    else { q.toast = true; q.answer = ""; setTimeout(() => { S.quick.text = ""; S.quick.toast = false; if (S.screen === "quick") { render(); $("#quick-input").focus(); } }, 1400); }
    render();
    const qi = $("#quick-input"); qi && qi.focus();
  }

  // ---------- actions ----------
  const A = {
    "set-mode": (el) => { S.mode = el.dataset.v === "Расширенный" ? "extended" : "simple"; persist(); render(); },
    "set-theme": (el) => { S.themeChoice = el.dataset.v; persist(); render(); },
    "set-density": (el) => { S.density = el.dataset.v === "Компактная" ? "compact" : "normal"; persist(); render(); },
    "toggle-prod": (el) => { S.prod = el.checked; persist(); toast(S.prod ? "Модуль включён: появились «Сегодня», «Входящие», «Действия», «Цели»" : "Модуль выключен: экраны скрыты, данные сохранены, токены не тратятся"); render(); },
    "toggle-sidebar": () => { S.sidebar = !S.sidebar; render(); },
    palette: () => openPalette(),
    "close-palette": () => closePalette(),
    toast: (el) => toast(el.dataset.msg),
    "toggle-done": (el) => { const id = +el.dataset.id; S.done.has(id) ? S.done.delete(id) : S.done.add(id); if (S.done.has(id)) toast("Сделано · Отменить: ⌘Z"); render(); },
    resolve: (el) => { S.resolved[el.dataset.id] = el.dataset.msg; S.editing = null; render(); },
    unresolve: (el) => { delete S.resolved[el.dataset.id]; render(); },
    edit: (el) => { S.editing = S.editing === el.dataset.id ? null : el.dataset.id; render(); },
    "accept-all": () => { LH.data.inbox.forEach((i) => { if (!S.resolved[i.id]) S.resolved[i.id] = i.kind.startsWith("Когда") ? "В «Когда-нибудь»" : i.kind === "Справка" ? "В документы «Квартира»" : "В «Следующие действия»"; }); render(); },
    ctx: (el) => { S.ctxFilter = el.dataset.ctx; render(); },
    "open-task": (el) => { S.sel = +el.dataset.id; S.inspector = { kind: "task", id: S.sel }; render(); },
    "open-run": (el) => { S.selRun = +el.dataset.id; S.inspector = { kind: "run", id: S.selRun }; render(); },
    "open-diff": () => { S.inspector = { kind: "diff" }; render(); },
    "close-inspector": () => { S.inspector = null; S.sel = null; S.selRun = null; render(); },
    "toggle-steps": () => { S.stepsOpen = !S.stepsOpen; S.chatAtBottom = false; render(); },
    "toggle-facts": () => { S.factsOpen = !S.factsOpen; S.chatAtBottom = false; render(); },
    "approval-yes": () => { S.approval = "done"; S.inspector = null; toast("Применено · budget.xlsx сохранён, предыдущая версия в истории"); render(); },
    "approval-no": () => { S.approval = "rejected"; S.inspector = null; render(); },
    "approval-undo": () => { S.approval = "pending"; render(); },
    send: () => send(($("#composer") || {}).value),
    stop: () => finish(true),
    "mem-tab": (el) => { S.memTab = el.dataset.tab; render(); },
    "mem-yes": (el) => { S.memResolved[el.dataset.id] = "Запомнено"; render(); },
    "mem-no": (el) => { S.memResolved[el.dataset.id] = "Не запоминаю"; render(); },
    forget: (el) => { S.forgotten.add(+el.dataset.id); toast("Факт забыт · Отменить: ⌘Z"); render(); },
    pin: (el) => { const id = +el.dataset.id; S.pinned.has(id) ? S.pinned.delete(id) : S.pinned.add(id); render(); },
    "set-sec": (el) => { S.setSec = el.dataset.sec; render(); },
    "set-tone": (el) => { S.tone = el.dataset.v; render(); },
    "set-freq": (el) => { S.freq = el.dataset.v; render(); },
  };

  document.addEventListener("click", (e) => {
    const g = e.target.closest("[data-go]");
    const a = e.target.closest("[data-act]");
    // the innermost element wins (a checkbox inside a clickable row)
    if (a && (!g || g.contains(a))) {
      const fn = A[a.dataset.act];
      if (fn) { if (a.tagName === "A") e.preventDefault(); fn(a, e); }
      return;
    }
    if (g) { e.preventDefault(); go(g.dataset.go); }
  });
  document.addEventListener("change", (e) => { if (e.target.id === "proto-screen") go(e.target.value); });

  // ---------- ⌘K palette ----------
  const EN = "`qwertyuiop[]asdfghjkl;'zxcvbnm,.";
  const RU = "ёйцукенгшщзхъфывапролджэячсмитьбю";
  const toRu = (s) => s.replace(/./g, (c) => { const i = EN.indexOf(c); return i >= 0 ? RU[i] : c; });
  const norm = (s) => s.toLowerCase().replace(/ё/g, "е");
  function commands() {
    const list = [];
    const add = (group, title, run, opts = {}) => list.push({ group, title, run, ...opts });
    if (S.screen === "chat" && S.streaming) add("Сейчас", "Остановить ответ", () => finish(true), { key: "Esc", kw: "стоп stop" });
    if (S.screen === "chat" && S.approval === "pending") add("Сейчас", "Применить правку budget.xlsx", () => A["approval-yes"](), { key: "⌘⏎", kw: "разрешить подтвердить" });
    if (S.screen === "inbox") add("Сейчас", "Принять все предложения", () => A["accept-all"](), { kw: "разобрать" });
    if (S.screen === "next" && S.sel) add("Сейчас", "Отметить выбранное сделанным", () => { S.done.add(S.sel); render(); }, { kw: "готово done" });
    LH.screens.filter((s) => s.id !== "goal").forEach((s) => {
      if (!S.prod && prodIds.includes(s.id)) return;
      add("Перейти", s.title, () => go(s.id), { key: s.key ? "⌘" + s.key : s.id === "quick" ? "⌥⇧Space" : "", icon: s.icon, kw: s.nav === "ext" ? "расширенный отладка" : "", ext: s.nav === "ext" });
    });
    if (S.prod) add("Создать", "Задачу во входящие", () => go("quick"), { key: "⌥⇧Space", icon: "inbox", kw: "новая задача захват" });
    if (S.prod) add("Создать", "Цель", () => toast("Новая цель: агент задаст 3–5 вопросов в чате"), { icon: "goals", kw: "новая цель" });
    add("Создать", "Новый чат", () => go("chat"), { key: "⌘N", icon: "chat" });
    add("Настройки", S.mode === "extended" ? "Выключить Расширенный режим" : "Включить Расширенный режим", () => { S.mode = S.mode === "extended" ? "simple" : "extended"; persist(); render(); }, { kw: "режим простой pro" });
    add("Настройки", effectiveTheme() === "dark" ? "Светлая тема" : "Тёмная тема", () => { S.themeChoice = effectiveTheme() === "dark" ? "Светлая" : "Тёмная"; persist(); render(); }, { kw: "тема оформление" });
    add("Настройки", S.prod ? "Выключить модуль «Продуктивность и цели»" : "Включить модуль «Продуктивность и цели»", () => { S.prod = !S.prod; persist(); if (!S.prod && prodIds.includes(S.screen)) S.screen = "chat"; render(); }, { kw: "модули задачи" });
    add("Настройки", S.sidebar ? "Скрыть боковую панель" : "Показать боковую панель", () => A["toggle-sidebar"](), { key: "⌘\\" });
    if (S.mode === "extended") {
      add("Для опытных", "Скопировать CLI-команду текущего экрана", () => toast(`Скопировано: lh ${S.screen}`), { kw: "cli терминал" });
      add("Для опытных", "Сменить модель…", () => toast("Выбор модели — в строке под полем ввода чата"), { kw: "model gpt" });
    }
    return list;
  }
  function score(c, q) {
    if (!q) return 1;
    const hay = norm(c.title + " " + (c.kw || ""));
    for (const v of [norm(q), norm(toRu(q))]) {
      if (hay.startsWith(v)) return 4;
      if (hay.includes(" " + v)) return 3;
      if (hay.includes(v)) return 2;
      let i = 0;
      for (const ch of hay) if (ch === v[i]) i++;
      if (i === v.length && v.length > 1) return 1;
    }
    return 0;
  }
  let palItems = [], palSel = 0, palReturn = null;
  function renderPalette() {
    const q = $("#pal-input").value.trim();
    palItems = commands().map((c) => ({ c, s: score(c, q) })).filter((x) => x.s > 0).sort((a, b) => (q ? b.s - a.s : 0)).map((x) => x.c);
    if (q) palItems.push({ group: "Спросить агента", title: `Спросить: «${q}»`, run: () => { go("chat"); send(q); }, icon: "chat", key: "⏎" });
    if (!q) { // keep groups in canonical order without a query
      const order = ["Сейчас", "Перейти", "Создать", "Настройки", "Для опытных"];
      palItems.sort((a, b) => order.indexOf(a.group) - order.indexOf(b.group));
    }
    palSel = Math.min(palSel, palItems.length - 1);
    let last = "";
    $("#pal-results").innerHTML = palItems.map((c, i) => {
      const g = c.group !== last ? `<div class="grp">${c.group}</div>` : "";
      last = c.group;
      return `${g}<div class="item" role="option" data-i="${i}" aria-selected="${i === palSel}">${icon(c.icon || "next")}<span class="t">${esc(c.title)}</span>${c.ext && S.mode !== "extended" ? '<span class="badge info">Расширенный</span>' : ""}${c.key ? `<span class="kbd">${c.key}</span>` : ""}</div>`;
    }).join("") || '<div class="hint">Ничего не найдено</div>';
    const selEl = $('#pal-results [aria-selected="true"]');
    selEl && selEl.scrollIntoView({ block: "nearest" });
  }
  function openPalette() {
    palReturn = document.activeElement;
    $("#scrim").classList.add("open");
    $("#palette").classList.add("open");
    const inp = $("#pal-input");
    inp.value = "";
    palSel = 0;
    renderPalette();
    inp.focus();
  }
  function closePalette() {
    $("#scrim").classList.remove("open");
    $("#palette").classList.remove("open");
    if (palReturn && document.contains(palReturn)) palReturn.focus();
  }
  const palOpen = () => $("#palette").classList.contains("open");
  function runPal(i) { const c = palItems[i]; if (!c) return; closePalette(); c.run(); }

  // ---------- keyboard ----------
  document.addEventListener("keydown", (e) => {
    const mod = e.metaKey || e.ctrlKey;
    const typing = /INPUT|TEXTAREA|SELECT/.test(document.activeElement && document.activeElement.tagName);
    if (mod && e.key.toLowerCase() === "k" || mod && e.key.toLowerCase() === "л") { e.preventDefault(); palOpen() ? closePalette() : openPalette(); return; }
    if (palOpen()) {
      if (e.key === "Escape") { e.preventDefault(); closePalette(); }
      else if (e.key === "ArrowDown") { e.preventDefault(); palSel = Math.min(palSel + 1, palItems.length - 1); renderPalette(); }
      else if (e.key === "ArrowUp") { e.preventDefault(); palSel = Math.max(palSel - 1, 0); renderPalette(); }
      else if (e.key === "Enter") { e.preventDefault(); runPal(palSel); }
      return;
    }
    if (mod && /^[1-6]$/.test(e.key)) {
      const s = LH.screens.find((x) => x.key === e.key);
      if (s) { e.preventDefault(); go(s.id); }
      return;
    }
    if (mod && e.key === ",") { e.preventDefault(); go("settings"); return; }
    if (mod && e.key === "\\") { e.preventDefault(); A["toggle-sidebar"](); return; }
    if (S.screen === "quick" && document.activeElement && document.activeElement.id === "quick-input") {
      if (e.key === "Enter") { e.preventDefault(); quickCapture(mod); }
      if (e.key === "Escape") { S.quick = { text: "", answer: "", toast: false }; render(); toast("Окно закрыто"); }
      return;
    }
    if (S.screen === "chat") {
      if (e.key === "Escape" && S.streaming) { e.preventDefault(); finish(true); return; }
      if (mod && e.key === "Enter" && S.approval === "pending") { e.preventDefault(); A["approval-yes"](); return; }
      if (e.target.id === "composer" && e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); send(e.target.value); return; }
    }
    if (e.key === "Escape" && S.inspector) { A["close-inspector"](); return; }
    if (typing) return;
    if (S.screen === "inbox") {
      const first = LH.data.inbox.find((i) => !S.resolved[i.id]);
      if (!first) return;
      if (e.key === "Enter") { e.preventDefault(); S.resolved[first.id] = first.now ? "В «Следующие действия»" : first.kind.startsWith("Когда") ? "В «Когда-нибудь»" : first.kind === "Справка" ? "В документы «Квартира»" : "В «Следующие действия»"; render(); }
      if (e.key.toLowerCase() === "e" || e.key.toLowerCase() === "у") { S.editing = first.id; render(); }
    }
    if (S.screen === "next" && e.key === "Enter" && e.target.closest && e.target.closest('[data-act="open-task"]')) { A["open-task"](e.target.closest('[data-act="open-task"]')); }
  });
  $("body"); // noop for linters
  document.addEventListener("input", (e) => { if (e.target.id === "pal-input") { palSel = 0; renderPalette(); } });
  document.addEventListener("mousemove", (e) => { const it = e.target.closest && e.target.closest("#pal-results .item"); if (it && +it.dataset.i !== palSel) { palSel = +it.dataset.i; renderPalette(); } });
  document.addEventListener("click", (e) => { const it = e.target.closest && e.target.closest("#pal-results .item"); if (it) runPal(+it.dataset.i); });
  if (window.matchMedia) window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => applyRoot());
  // the host frame may switch its theme variables at runtime
  new MutationObserver(() => { if (S.themeChoice === "Системная") applyRoot(); }).observe(root, { attributes: true, attributeFilter: ["class", "style"] });
  window.addEventListener("message", () => setTimeout(() => { if (S.themeChoice === "Системная") applyRoot(); }, 0));

  shell();
  if (!S.prod && prodIds.includes(S.screen)) S.screen = "chat";
  render();
})();
