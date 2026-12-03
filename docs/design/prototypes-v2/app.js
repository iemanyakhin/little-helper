/* Little Helper prototypes v2 — shell (navigation v2), banner + update flow, «Сделано · Отменить» toasts,
   unified ⌘K search, modes, theme, fake interactions. */
(function () {
  "use strict";
  const LH = window.LH;
  const root = document.documentElement;
  const $ = (s, el = document) => el.querySelector(s);
  const esc = LH.esc;
  const icon = LH.icon;
  const small = (n, sz = 14) => icon(n).replace("<svg", `<svg width="${sz}" height="${sz}" style="stroke:currentColor;fill:none;stroke-width:1.5"`);

  // ---------- state ----------
  let saved = {};
  try { saved = JSON.parse(localStorage.getItem("lh-proto-v2") || "{}"); } catch (e) { saved = {}; }
  const S = (LH.state = {
    screen: document.body.dataset.screen || "overview",
    mode: saved.mode || "simple",
    themeChoice: saved.themeChoice || "Системная",
    svc: "ok", // ok | outdated | updated
    modal: null, // keychain | updating
    updStep: 0,
    sidebar: true,
    done: new Set(),
    resolved: {},
    captures: [],
    review: false,
    thread: "t1",
    threads: LH.data.threads.map((t) => ({ ...t })),
    newN: 0,
    chatQ: "",
    chatFilter: "all",
    showArchive: false,
    tMenu: null,
    tMenuHead: false,
    tMove: null,
    tRename: null,
    projPick: false,
    projId: "p1",
    projTab: "chats",
    stepsOpen: false,
    t1off: new Set(),
    batch: "pending",
    bOff: new Set(),
    bOpen: new Set([0]),
    bDoneN: 0,
    bDoneSet: new Set(),
    chat: [],
    draft: "",
    streaming: false,
    memTab: "facts",
    memResolved: {},
    forgotten: new Set(),
    pinned: new Set(),
    factMenu: null,
    editFact: null,
    prep: false,
    searchQ: "Иван",
    searchType: "all",
    sysTab: "log",
    setSec: "keys",
    keys: { openrouter: "7f3a" },
    keyEdit: null,
    kcSeen: false,
    tg: "none",
    report: false,
    permLevel: 1,
    wiz: { step: 0, svc: 0, auth: "chatgpt", signing: false, signed: false, keySaved: false, model: "main", mods: { tasks: true, goals: false }, cal: false, calAsk: false },
  });
  const fromHash = location.hash.slice(1);
  if (fromHash && LH.screen(fromHash)) S.screen = fromHash;
  function persist() { try { localStorage.setItem("lh-proto-v2", JSON.stringify({ mode: S.mode, themeChoice: S.themeChoice })); } catch (e) { /* sandboxed frame */ } }

  // "System" theme: inside Lor's artifact frame follow the host's --background; elsewhere the OS setting.
  function hostDark() {
    const probe = document.createElement("i");
    probe.style.cssText = "position:absolute;visibility:hidden;color:var(--background, rgb(1, 2, 3))";
    document.documentElement.appendChild(probe);
    const m = getComputedStyle(probe).color.match(/[\d.]+/g);
    probe.remove();
    if (!m || (m[0] === "1" && m[1] === "2" && m[2] === "3")) return null;
    const [r, g, b] = m.map(Number);
    return 0.2126 * r + 0.7152 * g + 0.0722 * b < 128;
  }
  const sysDark = () => { const h = hostDark(); return h !== null ? h : !!(window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches); };
  const effectiveTheme = () => (S.themeChoice === "Тёмная" ? "dark" : S.themeChoice === "Светлая" ? "light" : sysDark() ? "dark" : "light");

  // ---------- shell ----------
  function navItem(s) {
    const cur = S.screen === s.id || LH.screen(S.screen).parent === s.id;
    let extra = "";
    if (s.id === "inbox") { const n = LH.data.inbox.length - Object.keys(S.resolved).length; extra = n ? `<span class="count num">${n}</span>` : ""; }
    if (s.id === "chat" && S.batch === "pending") extra = '<span class="count attn" title="Нужно ваше решение">1</span>';
    if (s.id === "memory" && S.svc === "outdated") extra = '<span class="upd" title="«Люди» появятся после обновления службы"></span>';
    if (s.id === "memory" && S.svc !== "outdated") { const n = LH.data.suggested.filter((x) => !S.memResolved[x.id]).length; extra = n ? `<span class="count num">${n}</span>` : ""; }
    return `<button class="nav-item ${s.nav === "sys" ? "sys x-only" : ""}" data-go="${s.id}" ${cur ? 'aria-current="page"' : ""} title="${s.title}${s.key ? ` (⌘${s.key})` : ""}">${icon(s.icon)}<span class="label">${s.title}</span>${extra}</button>`;
  }
  function sidebarHTML() {
    const by = (g) => LH.screens.filter((s) => s.nav === g).map(navItem).join("");
    return `${by("main")}${by("sys")}<div class="grow"></div>${by("bottom")}`;
  }
  function shell() {
    const opts = (f) => LH.screens.filter(f).map((s) => `<option value="${s.id}">${s.title}</option>`).join("");
    document.body.innerHTML = `
      <header class="proto-bar">
        <h1>Little Helper — прототипы v2</h1>
        <label>Экран <select id="proto-screen" aria-label="Экран">
          <optgroup label="Прототип">${opts((s) => s.group === "proto")}</optgroup>
          <optgroup label="Окно приложения">${opts((s) => s.group !== "proto")}</optgroup></select></label>
        <span class="spacer"></span>
        <div class="seg" role="group" aria-label="Служба"><button data-act="svc" data-v="ok">Служба: актуальна</button><button data-act="svc" data-v="outdated">устарела</button></div>
        <div class="seg" role="group" aria-label="Режим"><button data-act="set-mode" data-v="Простой">Простой</button><button data-act="set-mode" data-v="Расширенный">Расширенный</button></div>
        <div class="seg" role="group" aria-label="Тема"><button data-act="set-theme" data-v="Светлая">Светлая</button><button data-act="set-theme" data-v="Тёмная">Тёмная</button></div>
      </header>
      <div class="proto-note" id="proto-note"></div>
      <div class="window" id="win">
        <div class="titlebar">
          <div class="row-flex" style="gap:12px"><div class="lights" aria-hidden="true"><i></i><i></i><i></i></div><button class="icon-btn" data-act="toggle-sidebar" aria-label="Скрыть боковую панель (⌘\\)">${icon("sidebar")}</button></div>
          <button class="searchbtn" data-act="palette">${small("search")}<span>Поиск: люди, факты, дела…</span><span class="kbd">⌘K</span></button>
          <div class="right" id="tb-right"></div>
        </div>
        <div class="main"><nav class="sidebar" id="sidebar" aria-label="Разделы"></nav><div class="content-wrap"><div id="banner"></div><main class="content" id="content" tabindex="-1"></main></div><aside class="inspector" aria-hidden="true"></aside></div>
        <div class="statusbar x-only"><span class="row-flex" style="gap:6px"><span class="dot ${S.svc === "outdated" ? "warn" : "ok"}" id="sb-dot"></span><span id="sb-svc">lhd работает</span></span><span>chatgpt/gpt-6-luna</span><span>сегодня 0,43 $</span><span class="push">память: 1 214 фактов · бэкап 03:00</span></div>
        <div class="scrim" id="scrim" data-act="close-palette"></div>
        <div class="palette v2" id="palette" role="dialog" aria-modal="true" aria-label="Поиск и команды"><input id="pal-input" placeholder="Человек, факт, дело, документ или команда…" aria-label="Поиск" autocomplete="off" role="combobox" aria-expanded="true" aria-controls="pal-results"><div class="results" id="pal-results" role="listbox" aria-label="Результаты"></div>
          <div class="foot"><span>↑↓ выбрать</span><span>⏎ открыть</span><span>⌘⏎ спросить помощника</span><span class="push">ищет по началу слов, в любой раскладке</span></div></div>
        <div id="modal"></div>
        <div class="toasts" id="toasts" role="status" aria-live="polite"></div>
      </div>`;
  }

  function applyRoot() {
    root.dataset.mode = S.mode;
    root.dataset.prod = "on";
    root.dataset.sidebar = S.sidebar ? "shown" : "hidden";
    root.dataset.theme = effectiveTheme();
    document.querySelectorAll('.proto-bar [data-act="set-mode"]').forEach((b) => b.setAttribute("aria-pressed", String((b.dataset.v === "Расширенный") === (S.mode === "extended"))));
    const eff = effectiveTheme();
    document.querySelectorAll('.proto-bar [data-act="set-theme"]').forEach((b) => b.setAttribute("aria-pressed", String((b.dataset.v === "Тёмная") === (eff === "dark"))));
    document.querySelectorAll('.proto-bar [data-act="svc"]').forEach((b) => b.setAttribute("aria-pressed", String((b.dataset.v === "outdated") === (S.svc === "outdated"))));
  }

  function bannerHTML() {
    if (S.screen === "wizard") return "";
    if (S.svc === "outdated") return `<div class="banner"><span class="dot warn"></span><div class="what"><b>Доступно обновление службы.</b> <span>Появятся «Люди» в Памяти и ещё 2 функции. Займёт меньше минуты.</span></div><button class="btn ghost sm" data-act="set-sec-go" data-sec="service">Что нового</button><button class="btn primary sm" data-act="upd-start">Обновить службу</button></div>`;
    if (S.svc === "updated") return `<div class="banner ok"><span class="dot ok"></span><div class="what"><b>Служба обновлена до 0.0.2.</b> <span>«Люди» теперь в Памяти.</span></div><button class="btn ghost sm" data-act="svc-dismiss">Закрыть</button></div>`;
    return "";
  }

  function modalHTML() {
    if (S.modal === "keychain") return `<div class="modal-scrim"><div class="modal" role="dialog" aria-modal="true" aria-labelledby="m-t"><h2 id="m-t">Перед обновлением</h2>
      <p>macOS спросит разрешение на доступ к связке ключей — там хранятся ваши ключи и вход в ChatGPT. Нажмите <b>«Разрешать всегда»</b>.</p>
      <div class="keychain-mock" aria-hidden="true"><span class="lock">${icon("lock")}</span><div><b>«lhd» хочет использовать ваш конфиденциальный ключ «little-helper» в связке ключей.</b><div class="fake-btns"><span class="hl">Разрешать всегда</span><span>Отказать</span><span>Разрешить</span></div></div></div>
      <p class="muted small">Окно появится один раз на каждое обновление, пока приложение не подписано сертификатом Apple. ${S.streaming ? "<b>Сейчас помощник отвечает — обновлю, когда он закончит.</b>" : "Если помощник сейчас отвечает, обновление подождёт конца ответа."}</p>
      <div class="btn-row"><button class="btn ghost" data-act="modal-close">Позже</button><button class="btn primary" data-act="upd-go">Продолжить</button></div></div></div>`;
    if (S.modal === "updating") {
      const steps = ["Копирую новую службу", "Перезапускаю", "Проверяю, что всё работает"];
      return `<div class="modal-scrim"><div class="modal" role="dialog" aria-modal="true" aria-labelledby="m-t"><h2 id="m-t">${S.updStep > 3 ? "Служба обновлена до 0.0.2" : "Обновляю службу…"}</h2>
        <ul class="steps-list">${steps.map((n, i) => `<li class="${S.updStep > i + 1 ? "done" : S.updStep === i + 1 ? "run" : "wait"}"><span class="st">${S.updStep > i + 1 ? "✓" : ""}</span>${n}</li>`).join("")}</ul>
        ${S.updStep === 2 ? '<p class="callout" style="margin-top:16px">Если macOS показала окно про связку ключей — нажмите «Разрешать всегда».</p>' : ""}
        ${S.updStep > 3 ? `<p class="muted" style="margin-top:16px">Появились: «Люди» в Памяти, единый поиск, отмена правок документов. ${S.mode === "extended" ? '<span class="mono">api 1 → 2</span>' : ""}</p><div class="btn-row"><button class="btn primary" data-act="upd-done">Готово</button></div>` : '<div class="btn-row"><button class="btn ghost" disabled>Не закрывайте приложение</button></div>'}
      </div></div>`;
    }
    if (S.modal === "erase") return `<div class="modal-scrim"><div class="modal" role="dialog" aria-modal="true" aria-labelledby="m-t"><h2 id="m-t">Удалить факт навсегда?</h2><p>Факт и вся его история будут стёрты. Это нельзя отменить. Если нужно только, чтобы помощник его не учитывал, — выберите «Больше не учитывать».</p><div class="btn-row"><button class="btn ghost" data-act="modal-close">Отмена</button><button class="btn" data-act="erase-forget">Больше не учитывать</button><button class="btn primary" style="background:var(--status-danger-solid)" data-act="erase-yes">Удалить навсегда</button></div></div></div>`;
    return "";
  }

  function render() {
    applyRoot();
    const scr = LH.screen(S.screen);
    $("#win").classList.toggle("bare", S.screen === "wizard");
    $("#sidebar").innerHTML = sidebarHTML();
    $("#tb-right").innerHTML = `${S.batch === "pending" ? '<button class="badge warning" data-act="thread" data-id="t2" style="border:0">Нужно решение · 1</button>' : ""}<span class="privacy" title="Вопросы уходят в ChatGPT. Сменить: Настройки → Основное"><span class="dot cloud"></span>Облачные модели: можно</span>`;
    $("#banner").innerHTML = bannerHTML();
    const content = $("#content");
    const prev = content.scrollTop;
    content.innerHTML = LH.render[S.screen]();
    content.scrollTop = prev;
    $("#modal").innerHTML = modalHTML();
    $("#proto-screen").value = S.screen;
    $("#proto-note").innerHTML = scr.check ? `<b>Что проверить${scr.p ? " · " + scr.p : ""}:</b><span>${scr.check}</span>` : "<b>Обзор:</b><span>выберите экран — над окном появится, что на нём проверить.</span>";
    const dot = $("#sb-dot"); if (dot) dot.className = "dot " + (S.svc === "outdated" ? "warn" : "ok");
    const sbs = $("#sb-svc"); if (sbs) sbs.textContent = S.svc === "outdated" ? "lhd 0.0.1 · нужно 0.0.2" : "lhd 0.0.2 работает";
    if (S.screen === "chat") {
      const th = $("#thread");
      if (th && S.chatAtBottom) th.scrollTop = th.scrollHeight;
      const ta = $("#composer");
      if (ta) ta.addEventListener("input", () => (S.draft = ta.value));
    }
  }

  function go(id) {
    S.tMenu = null; S.tMove = null; S.projPick = false; S.tRename = null;
    if (!LH.screen(id)) return;
    if (id === "system" && S.mode !== "extended") { toast("«Система» видна в Расширенном режиме — переключите сверху"); return; }
    const changed = S.screen !== id;
    S.screen = id;
    S.factMenu = null;
    if (changed) { S.chatAtBottom = false; $("#content").scrollTop = 0; }
    render();
    if (changed) { $("#content").scrollTop = 0; $("#content").focus({ preventScroll: true }); }
  }
  LH.go = go;

  // ---------- toasts: «Сделано · Отменить» ----------
  let tid = 0;
  function toast(msg, opts = {}) {
    const box = $("#toasts");
    const id = ++tid;
    const ms = opts.undo ? 8000 : 3000;
    const el = document.createElement("div");
    el.className = "toast2";
    el.innerHTML = `${opts.undo ? '<span class="ok">✓</span>' : ""}<span class="tmsg">${esc(msg)}</span>${opts.open ? `<button data-t="open">${esc(opts.open[0])}</button>` : ""}${opts.undo ? '<button data-t="undo">Отменить</button>' : ""}${opts.undo ? `<i class="timer" style="animation-duration:${ms}ms"></i>` : ""}`;
    el.addEventListener("click", (e) => {
      const b = e.target.closest("button");
      if (!b) return;
      if (b.dataset.t === "undo") { opts.undo(); el.remove(); toast("Отменено"); }
      if (b.dataset.t === "open") { el.remove(); opts.open[1](); }
    });
    box.appendChild(el);
    while (box.children.length > 3) box.firstChild.remove();
    setTimeout(() => el.remove(), ms);
    return id;
  }
  LH.toast = toast;

  // ---------- chat (fake streaming) ----------
  let streamTimer = null;
  function send(text) {
    text = (text || "").trim();
    if (!text || S.streaming) return;
    const cur = S.threads.find((x) => x.id === S.thread);
    if (cur && cur.fresh && cur.title === "Новый разговор") { cur.title = text.length > 34 ? text.slice(0, 32) + "…" : text; cur.sub = text; }
    S.chat.push({ role: "user", text });
    const memo = /^запомни[:,]?\s*/i.test(text) ? text.replace(/^запомни[:,]?\s*/i, "") : null;
    const m = { role: "agent", text: "", thinking: true, streaming: true, memo: null };
    S.chat.push(m);
    S.draft = "";
    S.streaming = true;
    S.chatAtBottom = true;
    if (S.screen !== "chat") go("chat");
    S.chatAtBottom = true;
    render();
    const ANSWER = memo ? "Учту в следующих ответах." : /иван/i.test(text) ? "С Иваном стоит обсудить сроки запуска до февраля и кто пишет тексты для главной. Он ждёт от вас портфолио 2–3 дизайнеров — это дело пока без срока. Полная сводка — в карточке Ивана, кнопка «Подготовиться к встрече»." : /сегодня/i.test(text) ? "Сегодня 3 встречи: планёрка, обед с Олегом и в 15:00 Иван Петров. Срок один — план отчёта для Анны. Окно до встречи: 13:30–14:45." : "Это прототип: ответ выдуманный. Попробуйте «Запомни: …» — увидите строку «Запомнил · Отменить» вместо карточки.";
    const words = ANSWER.split(/(\s+)/);
    let i = 0;
    streamTimer = setTimeout(function tick() {
      if (m.thinking) { m.thinking = false; if (memo) m.memo = memo; render(); }
      m.text += words[i++] || "";
      const p = $("#stream-p");
      if (p) { p.innerHTML = esc(m.text) + '<span aria-hidden="true">▍</span>'; const th = $("#thread"); if (th) th.scrollTop = th.scrollHeight; }
      if (i < words.length) streamTimer = setTimeout(tick, 35);
      else { m.streaming = false; S.streaming = false; render(); if (memo) toast(`Запомнил: «${memo}»`, { undo: () => { m.memoOff = true; render(); }, open: ["Открыть в Памяти", () => go("memory")] }); }
    }, 600);
  }

  // ---------- update flow ----------
  function runUpdate() {
    S.modal = "updating"; S.updStep = 1; render();
    const tick = () => { S.updStep++; if (S.modal === "updating") render(); if (S.updStep <= 3) setTimeout(tick, 1100); };
    setTimeout(tick, 1100);
  }

  // ---------- wizard ----------
  function wizSvc() {
    const w = S.wiz; w.svc = 1; render();
    const tick = () => { w.svc++; if (S.screen === "wizard") render(); if (w.svc <= 3) setTimeout(tick, 900); };
    setTimeout(tick, 900);
  }

  // ---------- conversations ----------
  const th = (id) => S.threads.find((x) => x.id === id);
  // pid undefined = "from here": the open project page, else the project filter in Chat, else none
  function newChat(pid) {
    if (pid === undefined) pid = S.screen === "project" ? S.projId : S.screen === "chat" && S.chatFilter !== "all" && S.chatFilter !== "none" ? S.chatFilter : null;
    const id = "n" + ++S.newN;
    S.threads.unshift({ id, title: "Новый разговор", sub: "пока пусто", when: "сейчас", project: pid, model: "gpt-6-luna", fresh: true });
    S.thread = id; S.chat = []; S.draft = ""; S.showArchive = false; S.chatQ = "";
    go("chat");
    const c = $("#composer"); if (c) c.focus();
  }
  LH.newChat = newChat;

  // ---------- actions ----------
  const A = {
    "set-mode": (el) => { S.mode = el.dataset.v === "Расширенный" ? "extended" : "simple"; if (S.mode === "simple" && S.screen === "system") S.screen = "today"; persist(); render(); },
    "set-theme": (el) => { S.themeChoice = el.dataset.v; persist(); render(); },
    svc: (el) => { S.svc = el.dataset.v; if (S.screen === "overview" && S.svc === "outdated") S.screen = "today"; render(); },
    "svc-dismiss": () => { S.svc = "ok"; render(); },
    "toggle-sidebar": () => { S.sidebar = !S.sidebar; render(); },
    palette: () => openPalette(),
    "close-palette": () => closePalette(),
    toast: (el) => toast(el.dataset.msg),
    "modal-close": () => { S.modal = null; render(); },
    "upd-start": () => { if (S.svc !== "outdated") { S.svc = "outdated"; } S.modal = "keychain"; render(); },
    "upd-go": () => runUpdate(),
    "upd-done": () => { S.modal = null; S.svc = "updated"; render(); },
    "set-sec-go": (el) => { S.setSec = el.dataset.sec; go("settings"); },
    // today / inbox
    "toggle-done": (el) => { const id = +el.dataset.id; const t = LH.data.tasks.find((x) => x.id === id); if (S.done.has(id)) { S.done.delete(id); render(); return; } S.done.add(id); render(); toast(`Сделано: «${t.title}»`, { undo: () => { S.done.delete(id); render(); } }); },
    "review-later": () => { S.review = true; render(); toast("Напомню об итогах завтра в 10:00", { undo: () => { S.review = false; render(); } }); },
    prep: () => { S.prep = true; go("person"); },
    "prep-close": () => { S.prep = false; render(); },
    resolve: (el) => { const id = el.dataset.id; S.resolved[id] = el.dataset.msg; render(); toast(el.dataset.msg, { undo: () => { delete S.resolved[id]; render(); }, open: ["Открыть", () => go("today")] }); },
    unresolve: (el) => { delete S.resolved[el.dataset.id]; render(); },
    "accept-all": () => { const ids = []; LH.data.inbox.forEach((i) => { if (!S.resolved[i.id]) { ids.push(i.id); S.resolved[i.id] = i.parts[0][0] === "Дело" ? `${i.parts.length} дела добавлены` : i.parts[0][0] === "Справка" ? "Сохранено в проект «Квартира»" : "Отложено в «Когда-нибудь»"; } }); render(); if (ids.length) toast(`Разобрано: ${ids.length}`, { undo: () => { ids.forEach((id) => delete S.resolved[id]); render(); } }); },
    "capture-q": () => { S.captures.unshift(S.searchQ); go("inbox"); toast(`Записал во «Входящие»: «${S.searchQ}»`, { undo: () => { S.captures.shift(); render(); } }); },
    "ask-q": () => { newChat(null); send(S.searchQ); },
    // chat
    thread: (el) => { if (S.thread !== el.dataset.id) S.chat = []; S.thread = el.dataset.id; S.chatAtBottom = false; if (S.screen !== "chat") go("chat"); else render(); },
    "new-chat": (el) => newChat(el && el.dataset && el.dataset.p !== undefined ? el.dataset.p || null : undefined),
    "t-menu": (el) => { const id = el.dataset.id; const head = el.dataset.where === "head"; const same = S.tMenu === id && S.tMenuHead === head; S.tMenu = same ? null : id; S.tMenuHead = head; S.tMove = null; render(); },
    "t-move-open": (el) => { S.tMove = el.dataset.id; render(); },
    "t-move": (el) => { const t = th(el.dataset.id); const prev = t.project; const pid = el.dataset.p || null; if (prev === pid) { render(); return; } t.project = pid; render(); toast(pid ? `Перемещён в «${LH.projTitle(pid)}»` : "Теперь без проекта", { undo: () => { t.project = prev; render(); } }); },
    "t-pin": (el) => { const t = th(el.dataset.id); t.pinned = !t.pinned; render(); toast(t.pinned ? `Закреплён: «${t.title}»` : "Откреплён"); },
    "t-archive": (el) => { const t = th(el.dataset.id); t.archived = true; t.pinned = false; render(); toast(`В архиве: «${t.title}»`, { undo: () => { t.archived = false; render(); }, open: ["Архив", () => { S.showArchive = true; go("chat"); }] }); },
    "t-unarchive": (el) => { const t = th(el.dataset.id); t.archived = false; render(); toast(`Вернул из архива: «${t.title}»`); },
    "t-delete": (el) => {
      const i = S.threads.findIndex((x) => x.id === el.dataset.id); const t = S.threads[i]; const wasCur = S.thread === t.id;
      S.threads.splice(i, 1);
      if (wasCur) { const n = S.threads.find((x) => !x.archived); S.thread = n ? n.id : null; S.chat = []; }
      render();
      toast(`Удалён: «${t.title}»`, { undo: () => { S.threads.splice(i, 0, t); if (wasCur) S.thread = t.id; render(); } });
    },
    "t-rename": (el) => { S.tRename = el.dataset.id; S.tMenu = null; if (S.screen !== "chat") go("chat"); S.tRename = el.dataset.id; render(); const i = $("#rename-input"); if (i) { i.focus(); i.select(); } },
    "archive-view": () => { S.showArchive = !S.showArchive; S.chatQ = ""; render(); },
    "proj-pick": () => { S.projPick = !S.projPick; render(); },
    "open-project": (el) => { S.projId = el.dataset.id; S.projTab = "chats"; go("project"); },
    "proj-tab": (el) => { S.projTab = el.dataset.tab; render(); },
    "toggle-steps": () => { S.stepsOpen = !S.stepsOpen; render(); },
    "undo-item": (el) => { const i = +el.dataset.i; S.t1off.add(i); render(); toast(`Отменено: ${LH.ITEMS[i].k.toLowerCase()}`, { undo: () => { S.t1off.delete(i); render(); } }); },
    "undo-all": () => { const before = new Set(S.t1off); LH.ITEMS.forEach((_, i) => S.t1off.add(i)); render(); toast("Отменено всё: встреча, факт, напоминание, дело", { undo: () => { S.t1off = before; render(); } }); },
    "redo-all": () => { S.t1off = new Set(); render(); },
    "b-toggle": (el) => { const i = +el.dataset.i; S.bOff.has(i) ? S.bOff.delete(i) : S.bOff.add(i); render(); },
    "b-open": (el, e) => { e.preventDefault(); const i = +el.dataset.i; S.bOpen.has(i) ? S.bOpen.delete(i) : S.bOpen.add(i); render(); },
    "b-allow": (el) => {
      const set = new Set(LH.BATCH.map((_, i) => i).filter((i) => !S.bOff.has(i)));
      if (!set.size) return;
      S.batch = "done"; S.bDoneN = set.size; S.bDoneSet = set; S.chatAtBottom = true; render();
      const files = [...set].filter((i) => i < 2).length;
      toast(`Сделано: ${files ? `${files} ${files === 1 ? "файл изменён" : "файла изменены"}` : ""}${files && set.has(2) ? ", " : ""}${set.has(2) ? "выгрузка готова" : ""}${el.dataset.scope ? " · в «Отчёт Q4» больше не спрошу про файлы" : ""}`, files ? { undo: () => { S.batch = "pending"; render(); } } : {});
    },
    "b-deny": () => { S.batch = "rejected"; render(); },
    "batch-reset": () => { S.batch = "pending"; render(); },
    "undo-batch": () => { S.batch = "pending"; render(); toast("Правки отменены: budget.xlsx и письмо вернулись к прежним версиям"); },
    send: () => send(($("#composer") || {}).value),
    suggest: (el) => send(el.dataset.q),
    stop: () => { clearTimeout(streamTimer); S.streaming = false; const m = S.chat[S.chat.length - 1]; if (m) { m.streaming = false; m.thinking = false; } render(); },
    "memo-undo": (el) => { S.chat[+el.dataset.i].memoOff = true; render(); toast("Отменено: факт не сохранён"); },
    // memory
    "mem-tab": (el) => { S.memTab = el.dataset.tab; S.factMenu = null; render(); },
    "mem-yes": (el) => { const id = el.dataset.id; S.memResolved[id] = "Запомнено"; render(); toast("Запомнил", { undo: () => { delete S.memResolved[id]; render(); } }); },
    "mem-no": (el) => { S.memResolved[el.dataset.id] = "Не запоминаю"; render(); },
    "fact-menu": (el) => { const id = +el.dataset.id; S.factMenu = S.factMenu === id ? null : id; render(); },
    "fact-edit": (el) => { S.editFact = el.dataset.id ? +el.dataset.id : null; S.factMenu = null; render(); const i = $(".fact .input"); i && i.focus(); },
    "fact-save": () => { S.editFact = null; render(); toast("Исправлено · старая версия в истории", { undo: () => render() }); },
    pin: (el) => { const id = +el.dataset.id; S.pinned.has(id) ? S.pinned.delete(id) : S.pinned.add(id); S.factMenu = null; render(); },
    forget: (el) => { const id = +el.dataset.id; S.forgotten.add(id); S.factMenu = null; render(); toast("Больше не учитываю этот факт", { undo: () => { S.forgotten.delete(id); render(); } }); },
    "fact-restore": (el) => { S.forgotten.delete(+el.dataset.id); render(); },
    erase: (el) => { S.eraseId = +el.dataset.id; S.factMenu = null; S.modal = "erase"; render(); },
    "erase-forget": () => { S.forgotten.add(S.eraseId); S.modal = null; render(); },
    "erase-yes": () => { S.modal = null; render(); toast("Факт удалён навсегда"); },
    // search, system
    "s-type": (el) => { S.searchType = el.dataset.t; render(); },
    "sys-tab": (el) => { S.sysTab = el.dataset.tab; render(); },
    // settings
    "set-sec": (el) => { S.setSec = el.dataset.sec; render(); },
    "go-keys": () => { S.setSec = "keys"; go("settings"); },
    "key-edit": (el) => { S.keyEdit = el.dataset.id || null; render(); const i = $("#key-input"); i && i.focus(); },
    "key-save": (el) => { const id = el.dataset.id; const prev = S.keys[id]; S.keys[id] = (($("#key-input") || {}).value || "").slice(-4) || "a1b2"; S.keyEdit = null; S.kcSeen = true; render(); toast("Ключ сохранён в связке ключей", { undo: () => { if (prev) S.keys[id] = prev; else delete S.keys[id]; render(); } }); },
    "key-del": (el) => { const id = el.dataset.id; const prev = S.keys[id]; delete S.keys[id]; render(); toast("Ключ удалён", { undo: () => { S.keys[id] = prev; render(); } }); },
    "tg-token": () => { S.tg = "pair"; render(); },
    "tg-paired": () => { S.tg = "paired"; render(); toast("Телефон привязан — бот поздоровался"); },
    "tg-reset": () => { S.tg = "none"; render(); },
    report: () => { S.report = true; if (S.screen !== "settings") { S.setSec = "service"; go("settings"); } else render(); toast("Отчёт собран: без ключей, сообщений и фактов"); },
    "perm-level": (el) => { S.permLevel = +el.dataset.i; render(); },
    // wizard
    "wiz-go": (el) => { const i = +el.dataset.i; if (i <= S.wiz.step) { S.wiz.step = i; render(); } },
    "wiz-next": () => { S.wiz.step = Math.min(S.wiz.step + 1, 4); render(); },
    "wiz-back": () => { S.wiz.step = Math.max(S.wiz.step - 1, 0); render(); },
    "wiz-skip": () => { if (S.wiz.step === 0) S.wiz.svc = 4; S.wiz.step = Math.min(S.wiz.step + 1, 4); render(); },
    "wiz-svc": () => wizSvc(),
    "wiz-auth": (el) => { S.wiz.auth = el.dataset.v; render(); },
    "wiz-signin": () => { S.wiz.signing = true; render(); setTimeout(() => { S.wiz.signing = false; S.wiz.signed = true; if (S.screen === "wizard") render(); }, 1600); },
    "wiz-key": () => { S.wiz.keySaved = true; render(); },
    "wiz-model": (el) => { S.wiz.model = el.dataset.v; render(); },
    "wiz-mod": (el) => { S.wiz.mods[el.dataset.id] = el.checked; },
    "wiz-cal": () => { S.wiz.calAsk = true; render(); },
    "wiz-cal-ok": () => { S.wiz.calAsk = false; S.wiz.cal = true; render(); },
    "wiz-try": (el) => { newChat(null); send(el.dataset.q); },
    "wiz-finish": () => go("today"),
  };

  document.addEventListener("click", (e) => {
    const g = e.target.closest("[data-go]");
    const a = e.target.closest("[data-act]");
    if (a && (!g || g.contains(a))) {
      if (!["t-menu", "t-move-open", "proj-pick"].includes(a.dataset.act) && (S.tMenu || S.projPick)) { S.tMenu = null; S.tMove = null; S.projPick = false; }
      const fn = A[a.dataset.act];
      if (fn) { if (a.tagName === "A") e.preventDefault(); fn(a, e); }
      return;
    }
    if (g) { e.preventDefault(); go(g.dataset.go); return; }
    if (S.factMenu && !e.target.closest(".menu")) { S.factMenu = null; render(); }
    if ((S.tMenu || S.projPick) && !e.target.closest(".menu")) { S.tMenu = null; S.tMove = null; S.projPick = false; render(); }
  });
  document.addEventListener("change", (e) => { if (e.target.id === "proto-screen") go(e.target.value); if (e.target.dataset.change === "chat-filter") { S.chatFilter = e.target.value; render(); } });
  document.addEventListener("input", (e) => { if (e.target.id === "chat-q") { S.chatQ = e.target.value; render(); const i = $("#chat-q"); i.focus(); i.setSelectionRange(i.value.length, i.value.length); } });
  document.addEventListener("submit", (e) => {
    const f = e.target.dataset.form;
    e.preventDefault();
    if (f === "capture") { const i = $("#capture"); const v = i.value.trim(); if (!v) return; S.captures.unshift(v); render(); toast(`Записал во «Входящие»: «${v}»`, { undo: () => { S.captures = S.captures.filter((x) => x !== v); render(); } }); $("#capture").focus(); }
    if (f === "rename") { const t = th(e.target.dataset.id); const v = $("#rename-input").value.trim(); const prev = t.title; if (v) t.title = v; S.tRename = null; render(); if (v && v !== prev) toast("Переименован", { undo: () => { t.title = prev; render(); } }); }
    if (f === "search") { S.searchQ = $("#search-q").value.trim(); S.searchType = "all"; render(); const i = $("#search-q"); i.focus(); i.setSelectionRange(i.value.length, i.value.length); }
  });

  // ---------- ⌘K: unified search ----------
  const EN = "`qwertyuiop[]asdfghjkl;'zxcvbnm,.";
  const RU = "ёйцукенгшщзхъфывапролджэячсмитьбю";
  const toRu = (s) => s.replace(/./g, (c) => { const i = EN.indexOf(c.toLowerCase()); return i >= 0 ? RU[i] : c; });
  function commands() {
    const c = [];
    const add = (title, run, kw = "", key = "", ic = "cmd") => c.push({ type: "cmds", title, sub: kw, run, key, icon: ic });
    LH.screens.filter((s) => s.nav).forEach((s) => { if (s.nav === "sys" && S.mode !== "extended") return; add(`Открыть: ${s.title}`, () => go(s.id), "", s.key ? "⌘" + s.key : "", s.icon); });
    add("Обновить службу", () => A["upd-start"](), "служба версия");
    add("Новый чат", () => newChat(null), "разговор создать", "⌘N", "chat");
    const here = S.screen === "project" ? S.projId : S.screen === "chat" ? (th(S.thread) || {}).project : null;
    if (here) add(`Новый чат в проекте «${LH.projTitle(here)}»`, () => newChat(here), "разговор создать", "", "chat");
    add("Архив разговоров", () => { S.showArchive = true; go("chat"); }, "чаты архивные", "", "chat");
    add("Настроить заново", () => go("wizard"), "мастер первый запуск");
    add("Ключи и Telegram", () => A["go-keys"](), "секрет токен бот");
    add(S.mode === "extended" ? "Простой режим" : "Расширенный режим", () => { S.mode = S.mode === "extended" ? "simple" : "extended"; persist(); render(); }, "режим");
    add(effectiveTheme() === "dark" ? "Светлая тема" : "Тёмная тема", () => { S.themeChoice = effectiveTheme() === "dark" ? "Светлая" : "Тёмная"; persist(); render(); }, "тема");
    if (S.mode === "extended") ["Журнал работы", "Модели и расход", "Разрешения", "Навыки и подключения", "Доступ других ассистентов", "Поиск по памяти: отладка"].forEach((n, i) => add(`Система → ${n}`, () => { S.sysTab = ["log", "models", "perm", "skills", "mcp", "memdebug"][i]; go("system"); }, "", "", "system"));
    return c;
  }
  let palItems = [], palSel = 0, palReturn = null;
  function renderPalette() {
    const raw = $("#pal-input").value.trim();
    const alt = toRu(raw);
    const q = raw && !LH.index.concat(commands()).some((r) => LH.matchWords(raw, r.title + " " + (r.sub || ""))) && alt !== raw ? alt : raw;
    const groups = [];
    if (!q) {
      groups.push(["Недавнее", [LH.index[0], LH.index.find((r) => r.type === "threads"), LH.index.find((r) => r.type === "docs")]]);
      groups.push(["Команды", commands().slice(0, 7)]);
    } else {
      LH.types.forEach(([t, n]) => {
        const src = t === "cmds" ? commands() : LH.index.filter((r) => r.type === t);
        const hits = src.filter((r) => LH.matchWords(q, r.title + " " + (r.sub || "") + " " + (r.text || "")));
        if (hits.length) groups.push([n, hits.slice(0, t === "people" ? 4 : 3), hits.length]);
      });
      groups.push(["Действия", [
        { title: `Записать: «${q}»`, sub: "во «Входящие»", icon: "inbox", key: "", run: () => { S.captures.unshift(q); go("inbox"); toast(`Записал во «Входящие»: «${q}»`, { undo: () => { S.captures.shift(); render(); } }); } },
        { title: `Спросить помощника: «${q}»`, sub: "", icon: "chat", key: "⌘⏎", ask: true, run: () => { newChat(null); send(q); } },
        { title: "Показать все результаты", sub: "", icon: "search", key: "", run: () => { S.searchQ = q; S.searchType = "all"; go("search"); } },
      ]]);
    }
    palItems = [];
    const found = groups.filter((g) => g[0] !== "Действия").length;
    let html = q && raw !== q ? `<div class="hint">Раскладка: ищу «${esc(q)}»</div>` : "";
    if (q && !found) html += `<div class="empty">По «<b>${esc(q)}</b>» ничего не нашёл. Ищу по началу слов — попробуйте начать слово иначе. Или запишите это, или спросите помощника:</div>`;
    groups.forEach(([n, items, total]) => {
      html += `<div class="grp" role="presentation"><span>${n}</span>${total > items.length ? `<span>ещё ${total - items.length}</span>` : ""}</div>`;
      items.forEach((r) => {
        const i = palItems.length;
        palItems.push(r);
        html += `<div class="item" role="option" id="pal-o${i}" data-i="${i}" aria-selected="${i === palSel}">${icon(r.icon || "cmd")}<span class="t">${LH.hl(q, r.title)}</span>${r.sub ? `<span class="sub">${LH.hl(q, r.sub)}</span>` : ""}${r.key ? `<span class="kbd">${r.key}</span>` : ""}</div>`;
      });
    });
    $("#pal-results").innerHTML = html;
    palSel = Math.min(palSel, palItems.length - 1);
    $("#pal-input").setAttribute("aria-activedescendant", "pal-o" + palSel);
    const sel = $('#pal-results [aria-selected="true"]');
    sel && sel.scrollIntoView({ block: "nearest" });
  }
  function openPalette(q = "") {
    palReturn = document.activeElement;
    $("#scrim").classList.add("open");
    $("#palette").classList.add("open");
    const inp = $("#pal-input");
    inp.value = q;
    palSel = 0;
    renderPalette();
    inp.focus();
  }
  LH.openPalette = openPalette;
  function closePalette() {
    $("#scrim").classList.remove("open");
    $("#palette").classList.remove("open");
    if (palReturn && document.contains(palReturn)) palReturn.focus();
  }
  const palOpen = () => $("#palette").classList.contains("open");
  function runPal(i) {
    const r = palItems[i];
    if (!r) return;
    closePalette();
    if (r.run) r.run();
    else { if (r.go === "memory" && r.type === "people") S.memTab = "people"; if (r.thread) { S.thread = r.thread; S.chat = []; } go(r.go); }
  }

  // ---------- keyboard ----------
  document.addEventListener("keydown", (e) => {
    const mod = e.metaKey || e.ctrlKey;
    const k = e.key.toLowerCase();
    if (mod && (k === "k" || k === "л")) { e.preventDefault(); palOpen() ? closePalette() : openPalette(); return; }
    if (palOpen()) {
      if (e.key === "Escape") { e.preventDefault(); closePalette(); }
      else if (e.key === "ArrowDown") { e.preventDefault(); palSel = Math.min(palSel + 1, palItems.length - 1); renderPalette(); }
      else if (e.key === "ArrowUp") { e.preventDefault(); palSel = Math.max(palSel - 1, 0); renderPalette(); }
      else if (e.key === "Enter") { e.preventDefault(); if (mod) { const a = palItems.findIndex((x) => x.ask); if (a >= 0) runPal(a); } else runPal(palSel); }
      return;
    }
    if (S.modal && e.key === "Escape") { S.modal = null; render(); return; }
    if (mod && /^[1-7]$/.test(e.key)) { const s = LH.screens.find((x) => x.key === e.key); if (s) { e.preventDefault(); go(s.id); } return; }
    if (mod && e.key === ",") { e.preventDefault(); go("settings"); return; }
    if (mod && (e.key.toLowerCase() === "n" || e.key.toLowerCase() === "т")) { e.preventDefault(); newChat(); return; }
    if (e.key === "Escape" && (S.tMenu || S.projPick || S.tRename)) { S.tMenu = null; S.tMove = null; S.projPick = false; S.tRename = null; render(); return; }
    if (mod && e.key === "\\") { e.preventDefault(); A["toggle-sidebar"](); return; }
    if (S.screen === "chat") {
      if (mod && e.key === "Enter" && S.batch === "pending") { e.preventDefault(); A["b-allow"]({ dataset: {} }); return; }
      if (e.key === "Escape" && S.batch === "pending" && !/INPUT|TEXTAREA/.test(document.activeElement.tagName)) { A["b-deny"](); return; }
      if (e.target.id === "composer" && e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); send(e.target.value); return; }
    }
    if (e.key === "Escape" && S.factMenu) { S.factMenu = null; render(); }
  });
  document.addEventListener("input", (e) => { if (e.target.id === "pal-input") { palSel = 0; renderPalette(); } });
  document.addEventListener("mousemove", (e) => { const it = e.target.closest && e.target.closest("#pal-results .item"); if (it && +it.dataset.i !== palSel) { palSel = +it.dataset.i; renderPalette(); } });
  document.addEventListener("click", (e) => { const it = e.target.closest && e.target.closest("#pal-results .item"); if (it) runPal(+it.dataset.i); });
  window.addEventListener("hashchange", () => { const h = location.hash.slice(1); if (LH.screen(h)) go(h); });
  if (window.matchMedia) window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => applyRoot());
  new MutationObserver(() => { if (S.themeChoice === "Системная") applyRoot(); }).observe(root, { attributes: true, attributeFilter: ["class", "style"] });
  window.addEventListener("message", () => setTimeout(() => { if (S.themeChoice === "Системная") applyRoot(); }, 0));

  shell();
  if (S.mode !== "extended" && S.screen === "system") S.screen = "today";
  render();
  if (S.screen === "search" && document.body.dataset.palette !== "off") { /* full results page; ⌘K opens the palette */ }
})();
