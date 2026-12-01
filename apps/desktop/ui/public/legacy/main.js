// Main window: service screen, thread list, chat, approvals, settings.
import { invoke, follow, unfollow, listen } from "./api.js";
import { parseHash } from "./route.js";
import { S } from "./strings.js";
import * as stream from "./stream.js";
import {
  toolLine,
  errorText,
  commandError,
  shortTime,
  modelOptions,
  defaultModelChoice,
  truncate,
} from "./format.js";
import { startThread } from "./quickask.js";
import { resolveFacts, usedFactsLabel, rememberCard } from "./memory.js";
import { mountMemory } from "./memoryview.js";

const $ = (id) => document.getElementById(id);
const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
};

let view = stream.initial(null);
let models = null;
let settings = { default_model: null };
let banner = null; // {text, warn}
/** Seq to scroll to after a thread opens from a fact's source link. */
let focusSeq = null;
/** "Использованы факты": turns whose list is expanded, and resolved facts by id. */
const usedOpen = new Set();
const factCache = new Map();

/** Pending candidates poll (design §2). */
const BADGE_POLL_MS = 30_000;
/** Extraction runs after a turn finishes; look again a moment later. */
const BADGE_AFTER_TURN_MS = [500, 4_000];

// ---- static strings ----
$("service-title").textContent = S.serviceTitle;
$("service-text").textContent = S.serviceText;
$("service-start").textContent = S.serviceStart;
$("service-retry").textContent = S.retry;
$("new-thread").textContent = S.newThread;
$("open-settings").textContent = S.settings;
$("open-memory-label").textContent = S.memory;
$("input").placeholder = S.composerPlaceholder;
$("send").textContent = S.send;
$("stop").textContent = S.stop;
$("model-label").textContent = S.model + " ";
$("settings-title").textContent = S.settings;
$("settings-model-label").textContent = S.settingsDefaultModel;
$("settings-shortcut-label").textContent = S.settingsShortcut;
$("settings-shortcut-save").textContent = S.settingsShortcutSave;
$("settings-close").textContent = S.close;
$("choose-model-title").textContent = S.chooseModelTitle;
$("choose-model-text").textContent = S.chooseModelText;
$("choose-model-save").textContent = S.chooseModelSave;
$("choose-model-close").textContent = S.close;

// ---- startup and service ----
async function boot() {
  const h = await invoke("health");
  if (h.running) return showMain();
  showService(h.error);
}

function showService(error) {
  $("main").hidden = true;
  $("service").hidden = false;
  $("service-error").textContent = error ? String(error) : "";
}

$("service-retry").onclick = () => boot().catch(fail);
$("service-start").onclick = async () => {
  const b = $("service-start");
  b.disabled = true;
  b.textContent = S.serviceStarting;
  try {
    await invoke("install_service");
    await showMain();
  } catch (e) {
    $("service-error").textContent = commandError(e);
  } finally {
    b.disabled = false;
    b.textContent = S.serviceStart;
  }
};

async function showMain() {
  $("service").hidden = true;
  $("main").hidden = false;
  await Promise.all([loadModels(), loadThreads()]);
  render();
  memory.refreshCount();
  $("input").focus();
  if (models && !settings.default_model) showModelChoice();
}

// ---- first-run default model (spec: First-run default model) ----
async function showModelChoice() {
  if (!models) await loadModels();
  const { options, selected } = defaultModelChoice(models);
  const sel = $("choose-model-select");
  sel.replaceChildren();
  for (const o of options) {
    const label = o.usable ? o.label : `${o.label} (${S.keyState[o.key] ?? o.key})`;
    sel.append(new Option(label, o.value));
  }
  sel.value = settings.default_model || selected || options[0]?.value || "";
  $("choose-model-status").textContent = selected ? "" : S.noUsableModels;
  $("choose-model-save").disabled = !options.length;
  const d = $("choose-model");
  if (!d.open) d.showModal();
}

$("choose-model-close").onclick = () => $("choose-model").close();
$("choose-model-form").onsubmit = async (e) => {
  e.preventDefault();
  const model = $("choose-model-select").value;
  if (!model) return;
  try {
    settings = await invoke("set_default_model", { model });
    fillModelSelect($("model"), true);
    $("choose-model").close();
    $("input").focus();
  } catch (err) {
    $("choose-model-status").textContent = commandError(err);
  }
};

// ---- models and settings ----
async function loadModels() {
  try {
    [models, settings] = await Promise.all([invoke("list_models"), invoke("get_settings")]);
  } catch (e) {
    setBanner(commandError(e));
  }
  fillModelSelect($("model"), true);
}

function fillModelSelect(sel, withDefault) {
  const keep = sel.value;
  sel.replaceChildren();
  if (withDefault) {
    const label = settings.default_model
      ? `${S.defaultModel} (${settings.default_model})`
      : S.defaultModel;
    sel.append(new Option(label, ""));
  }
  const opts = modelOptions(models);
  if (!withDefault && settings.default_model && !opts.some((o) => o.value === settings.default_model)) {
    opts.unshift({ value: settings.default_model, label: settings.default_model });
  }
  for (const o of opts) sel.append(new Option(o.label, o.value));
  sel.value = withDefault ? keep || "" : settings.default_model || "";
}

$("open-settings").onclick = async () => {
  await loadModels();
  fillModelSelect($("settings-model"), false);
  const prov = $("providers");
  prov.replaceChildren();
  for (const p of models?.providers ?? []) {
    prov.append(el("div", "", `${p.id}: ${S.keyState[p.key] ?? p.key}`));
  }
  await showShortcut();
  $("settings").showModal();
};

$("settings-model").onchange = async (e) => {
  try {
    settings = await invoke("set_default_model", { model: e.target.value });
    fillModelSelect($("model"), true);
  } catch (err) {
    setBanner(commandError(err));
  }
};

async function showShortcut(status) {
  const s = status ?? (await invoke("get_shortcut"));
  $("settings-shortcut").value = s.shortcut;
  $("shortcut-status").textContent = s.registered
    ? `${s.shortcut}: ${S.shortcutOk}`
    : `${S.shortcutFailed}: ${s.error ?? ""}`;
}

$("settings-shortcut-save").onclick = async () => {
  try {
    await showShortcut(await invoke("set_shortcut", { shortcut: $("settings-shortcut").value }));
  } catch (e) {
    $("shortcut-status").textContent = commandError(e);
  }
};

// ---- threads ----
async function loadThreads() {
  let threads = [];
  try {
    threads = await invoke("list_threads");
  } catch (e) {
    return handleError(e);
  }
  const ul = $("thread-list");
  ul.replaceChildren();
  if (!threads.length) ul.append(el("li", "muted", S.noThreads));
  for (const t of threads) {
    const li = el("li", t.id === view.threadId ? "active" : "");
    li.append(el("div", "title", t.title || S.untitled));
    li.append(el("div", "meta", shortTime(t.updated_at)));
    li.onclick = () => openThread(t.id);
    ul.append(li);
  }
}

async function openThread(id, seq = null) {
  showChat();
  focusSeq = seq;
  setBanner(null);
  await unfollow();
  let events;
  try {
    events = await invoke("get_events", { threadId: id, after: 0 });
  } catch (e) {
    return handleError(e);
  }
  view = stream.fromEvents(id, events);
  render();
  await follow(id, view.lastSeq, onItem);
  loadThreads();
}

$("new-thread").onclick = async () => {
  showChat();
  await unfollow();
  view = stream.initial(null);
  setBanner(null);
  render();
  loadThreads();
  $("input").focus();
};

function onItem(item) {
  if (item.event && item.event.seq <= view.lastSeq) return;
  const wasRunning = stream.running(view);
  stream.apply(view, item);
  if (item.event?.type === "turn_failed") {
    setBanner(errorText(item.event.class, item.event.message));
  }
  if (item.reconnecting) banner = { text: S.reconnecting, warn: true };
  else if (banner?.warn && item.event) banner = null;
  if (wasRunning && !stream.running(view)) {
    loadThreads();
    for (const ms of BADGE_AFTER_TURN_MS) setTimeout(() => memory.refreshCount(), ms);
  }
  scheduleRender();
}

// ---- composer ----
$("composer").onsubmit = async (e) => {
  e.preventDefault();
  const text = $("input").value.trim();
  if (!text) return;
  const model = $("model").value || null;
  $("send").disabled = true;
  try {
    if (view.threadId) {
      await invoke("send_message", { threadId: view.threadId, text, model });
    } else {
      // create → follow → send: the first answer streams from its first delta (1.6)
      await startThread(text, model, invoke, async (id) => {
        await unfollow();
        view = stream.initial(id);
        await follow(id, 0, onItem);
      });
    }
    $("input").value = "";
    setBanner(null);
    await loadThreads();
  } catch (err) {
    handleError(err);
  } finally {
    $("send").disabled = false;
  }
};

$("input").onkeydown = (e) => {
  if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
    e.preventDefault();
    $("composer").requestSubmit();
  }
};

$("stop").onclick = async () => {
  if (!view.threadId) return;
  try {
    await invoke("stop", { threadId: view.threadId });
  } catch (e) {
    handleError(e);
  }
};

async function decide(callId, decision) {
  try {
    await invoke("resolve_approval", { threadId: view.threadId, callId, decision });
  } catch (e) {
    handleError(e);
  }
}

// ---- errors ----
function setBanner(text) {
  banner = text ? { text, warn: false } : null;
  renderBanner();
}

function handleError(e) {
  if (e && e.code === "not_running") return showService(e.message);
  setBanner(commandError(e));
}

function fail(e) {
  setBanner(commandError(e));
}

// ---- rendering ----
let pending = false;
function scheduleRender() {
  if (pending) return;
  pending = true;
  requestAnimationFrame(() => {
    pending = false;
    render();
  });
}

function renderBanner() {
  const b = $("banner");
  b.hidden = !banner;
  b.className = "banner" + (banner?.warn ? " warn" : "");
  b.textContent = banner?.text ?? "";
}

function render() {
  renderBanner();
  const box = $("transcript");
  const atBottom = box.scrollHeight - box.scrollTop - box.clientHeight < 40;
  box.replaceChildren(...view.entries.map(entryNode));
  if (atBottom) box.scrollTop = box.scrollHeight;
  const running = stream.running(view);
  $("stop").hidden = !running;
  if (focusSeq !== null && view.entries.length) {
    const nodes = [...box.querySelectorAll("[data-seq]")];
    const target =
      nodes.filter((n) => Number(n.dataset.seq) <= focusSeq).at(-1) ?? nodes[0];
    if (target) {
      target.classList.add("highlight");
      target.scrollIntoView({ block: "center" });
    }
    focusSeq = null;
  }
}

function entryNode(e) {
  switch (e.kind) {
    case "user":
      return withSeq(el("div", "msg user", e.text), e.seq);
    case "assistant": {
      const d = el("div", "msg assistant" + (e.streaming ? " streaming" : ""), e.text);
      if (e.stopped) d.append(el("span", "note", S.stopped));
      else if (e.partial) d.append(el("span", "note", S.partial));
      const ids = stream.usedFacts(view, e);
      if (ids.length) d.append(usedFactsNode(e.turnId, ids));
      return withSeq(d, e.seq);
    }
    case "tool": {
      const d = el("details", "tool" + (e.status === "error" ? " error" : ""));
      d.append(el("summary", "", toolLine(e, S)));
      if (e.args) d.append(el("pre", "", JSON.stringify(e.args, null, 2)));
      if (e.content) d.append(el("pre", "", truncate(e.content, 4000)));
      return d;
    }
    case "approval":
      return approvalCard(e);
    case "error":
      return el("div", "error-item", `${S.errorTitle}: ${errorText(e.errorClass, e.message)}`);
    case "stopped":
      return el("div", "stopped-item", S.stopped);
    default:
      return el("div");
  }
}

function withSeq(node, seq) {
  if (typeof seq === "number") node.dataset.seq = String(seq);
  return node;
}

/** Collapsed "Использованы факты (N)"; expanding resolves the texts (design §3). */
function usedFactsNode(turnId, ids) {
  const d = el("details", "used-facts");
  d.open = usedOpen.has(turnId);
  d.append(el("summary", "", usedFactsLabel(ids, S)));
  d.ontoggle = async () => {
    if (!d.open) return usedOpen.delete(turnId);
    usedOpen.add(turnId);
    const missing = ids.filter((id) => !factCache.has(id));
    if (missing.length) {
      for (const f of await resolveFacts(missing, invoke)) factCache.set(f.id, f);
      render();
    }
  };
  if (d.open) {
    const ul = el("ul");
    for (const id of ids) {
      const f = factCache.get(id);
      const li = el("li");
      if (!f) li.textContent = "…";
      else if (f.missing) li.append(el("span", "muted", S.factMissing));
      else {
        const b = el("button", "link", f.text);
        b.type = "button";
        b.onclick = () => showMemory(id);
        li.append(b);
        if (!f.current) li.append(el("span", "muted", ` (${S.factPast})`));
      }
      ul.append(li);
    }
    d.append(ul);
  }
  return d;
}

function approvalCard(e) {
  const pendingCard = e.status === "pending";
  const d = el("div", "card" + (pendingCard ? "" : " resolved"));
  if (e.tool === "memory_remember") {
    const r = rememberCard(e.args, S);
    d.append(el("h3", "", `${S.approvalTitle}: ${S.rememberTitle}`));
    d.append(el("blockquote", "", r.text));
    d.append(el("div", "muted", r.kind));
  } else {
    d.append(el("h3", "", `${S.approvalTitle}: ${e.tool} (${S.risk[e.risk] ?? e.risk})`));
    const details = e.details ?? JSON.stringify(e.args, null, 2);
    if (details) d.append(el("pre", "", details));
  }
  if (pendingCard) {
    const row = el("div", "row");
    const b = (label, decision, cls) => {
      const btn = el("button", cls, label);
      btn.onclick = () => {
        for (const x of row.querySelectorAll("button")) x.disabled = true;
        decide(e.callId, decision);
      };
      return btn;
    };
    row.append(b(S.allow, "allow", "primary"), b(S.deny, "deny"), b(S.allowThread, "allow_thread"));
    d.append(row);
  } else {
    d.append(el("div", "muted", S.decision[e.status] ?? e.status));
  }
  return d;
}

// ---- memory screen (add-memory-ui) ----
const memory = mountMemory({
  openThread: (id, seq) => openThread(id, seq).catch(fail),
  onCount: (n) => {
    const b = $("memory-badge");
    b.hidden = !n;
    b.textContent = String(n);
  },
});

function showChat() {
  $("memory-view").hidden = true;
  $("chat").hidden = false;
  $("open-memory").classList.remove("active");
}

async function showMemory(factId = null) {
  $("chat").hidden = true;
  $("memory-view").hidden = false;
  $("open-memory").classList.add("active");
  await memory.show(factId);
}

$("open-memory").onclick = () => showMemory().catch(fail);
setInterval(() => {
  if (!$("main").hidden) memory.refreshCount();
}, BADGE_POLL_MS);

listen("open-thread", (id) => openThread(id).catch(fail));
listen("choose-model", () => {
  if (!$("main").hidden) showModelChoice().catch(fail);
});

// Opened from the new UI shell with a target screen in the hash.
async function openFromHash() {
  const r = parseHash(location.hash);
  history.replaceState(null, "", location.pathname);
  if (!r || $("main").hidden) return;
  if (r.kind === "thread") await openThread(r.id);
  else if (r.kind === "memory") await showMemory();
  else if (r.kind === "new-thread") $("new-thread").click();
  else if (r.kind === "choose-model") await showModelChoice();
}

$("open-new-ui").textContent = S.newUi;
boot().then(openFromHash).catch(fail);
