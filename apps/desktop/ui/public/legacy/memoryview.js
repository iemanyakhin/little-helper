// Memory screen ("Память", add-memory-ui): the DOM side of memory.js.
import { invoke } from "./api.js";
import { S } from "./strings.js";
import { createMemory, KINDS, mcpClientOf, sourceOf, validity } from "./memory.js";
import { commandError } from "./format.js";

const $ = (id) => document.getElementById(id);
const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
};
const link = (label, onclick) => {
  const b = el("button", "link", label);
  b.type = "button";
  b.onclick = onclick;
  return b;
};

/**
 * Mount the screen. `openThread(threadId, seq)` shows a thread in the chat; `onCount(n)` gets
 * the number of pending candidates (sidebar badge).
 */
export function mountMemory({ openThread, onCount }) {
  const mem = createMemory(invoke, { openThread });
  let editing = null; // fact id being edited
  const historyOpen = new Set();
  let highlight = null;
  let erasing = null;

  $("memory-title").textContent = S.memory;
  $("memory-search").placeholder = S.memorySearch;
  $("memory-review-title").textContent = S.memoryReview;
  const kindSel = $("memory-kind");
  kindSel.append(new Option(S.memoryAllKinds, ""));
  for (const k of KINDS) kindSel.append(new Option(S.kind[k] ?? k, k));
  $("memory-search").oninput = (e) => {
    mem.query.text = e.target.value;
    render();
  };
  kindSel.onchange = (e) => {
    mem.query.kind = e.target.value;
    render();
  };
  $("erase-title").textContent = S.memoryEraseTitle;
  $("erase-text").textContent = S.memoryEraseText;
  $("erase-cancel").textContent = S.memoryCancel;
  $("erase-ok").textContent = S.memoryErase;
  $("erase-cancel").onclick = () => $("erase-confirm").close();
  $("erase-ok").onclick = () => {
    $("erase-confirm").close();
    const id = erasing;
    erasing = null;
    if (id) act(() => mem.erase(id));
  };

  function banner(text) {
    const b = $("memory-banner");
    b.hidden = !text;
    b.textContent = text ?? "";
  }

  async function act(fn) {
    try {
      banner(null);
      await fn();
    } catch (e) {
      banner(commandError(e));
    }
    render();
    onCount?.(mem.pendingCount());
  }

  function sourceNode(item) {
    const s = sourceOf(item);
    const client = mcpClientOf(item);
    if (client) return el("span", "", `${S.memoryFromMcp} ${client}`);
    if (!s) return el("span", "", S.memoryManual);
    return link(S.memorySource, () => mem.openSource(item));
  }

  function factNode(f) {
    const li = el("li", "fact" + (f.id === highlight ? " highlight" : ""));
    li.dataset.id = f.id;
    if (editing === f.id) {
      const ta = el("textarea");
      ta.rows = 2;
      ta.value = f.text;
      const kind = el("select");
      for (const k of KINDS) kind.append(new Option(S.kind[k] ?? k, k));
      kind.value = f.kind;
      const save = el("button", "primary", S.memorySave);
      save.type = "button";
      save.onclick = () => {
        const text = ta.value.trim();
        const upd = {};
        if (text && text !== f.text) upd.text = text;
        if (kind.value !== f.kind) upd.kind = kind.value;
        editing = null;
        if (!upd.text && !upd.kind) return render();
        act(async () => {
          const n = await mem.edit(f.id, upd);
          historyOpen.add(n.id);
        });
      };
      const cancel = el("button", "", S.memoryCancel);
      cancel.type = "button";
      cancel.onclick = () => {
        editing = null;
        render();
      };
      const row = el("div", "row");
      row.append(kind, el("span", "spacer"), cancel, save);
      li.append(ta, row);
      setTimeout(() => ta.focus());
      return li;
    }
    li.append(el("div", "text", f.text));
    const meta = el("div", "meta");
    meta.append(el("span", "tag", S.kind[f.kind] ?? f.kind));
    if (f.pinned) meta.append(el("span", "tag", S.memoryPinned));
    if (f.private) meta.append(el("span", "tag", S.memoryPrivate));
    meta.append(el("span", "", validity(f, S)), sourceNode(f));
    li.append(meta);
    const actions = el("div", "actions");
    actions.append(
      link(S.memoryEdit, () => {
        editing = f.id;
        render();
      }),
      link(S.memoryForget, () => act(() => mem.forget(f.id))),
      link(f.pinned ? S.memoryUnpin : S.memoryPin, () => act(() => mem.setPinned(f.id, !f.pinned))),
      link(f.private ? S.memoryMakePublic : S.memoryMakePrivate, () =>
        act(() => mem.setPrivate(f.id, !f.private)),
      ),
      link(historyOpen.has(f.id) ? S.memoryHideHistory : S.memoryHistory, () => {
        if (historyOpen.delete(f.id)) return render();
        historyOpen.add(f.id);
        act(() => mem.showHistory(f.id));
      }),
      link(S.memoryErase, () => {
        erasing = f.id;
        $("erase-fact").textContent = f.text;
        $("erase-confirm").showModal();
        $("erase-cancel").focus();
      }),
    );
    li.append(actions);
    const h = historyOpen.has(f.id) ? mem.history[f.id] : null;
    if (h) {
      const ul = el("ul", "history");
      for (const v of h) {
        ul.append(el("li", v.valid_to ? "past" : "", `${validity(v, S)}: ${v.text}`));
      }
      li.append(ul);
    }
    return li;
  }

  function candidateNode(c) {
    const li = el("li", "fact candidate");
    const ta = el("textarea");
    ta.rows = 2;
    ta.value = c.text;
    li.append(ta);
    const meta = el("div", "meta");
    meta.append(el("span", "tag", S.kind[c.kind] ?? c.kind));
    if (c.private) meta.append(el("span", "tag", S.memoryPrivate));
    meta.append(sourceNode(c));
    if (c.replaces) {
      meta.append(el("span", "", `${S.memoryReplaces}: «${c.replaces_text ?? c.replaces}»`));
    }
    li.append(meta);
    const row = el("div", "row end");
    const reject = el("button", "", S.memoryReject);
    reject.type = "button";
    reject.onclick = () => act(() => mem.reject(c.id));
    const accept = el("button", "primary", S.memoryAccept);
    accept.type = "button";
    accept.onclick = () => act(() => mem.accept(c.id, ta.value));
    row.append(reject, accept);
    li.append(row);
    return li;
  }

  function render() {
    $("memory-review").hidden = !mem.candidates.length;
    $("candidate-list").replaceChildren(...mem.candidates.map(candidateNode));
    const facts = mem.visible();
    const ul = $("fact-list");
    ul.replaceChildren(...facts.map(factNode));
    if (!facts.length) {
      ul.append(el("li", "muted", mem.facts.length ? S.memoryNoMatch : S.memoryEmpty));
    }
    if (highlight) {
      ul.querySelector(`[data-id="${CSS.escape(highlight)}"]`)?.scrollIntoView({ block: "center" });
    }
  }

  return {
    mem,
    /** Load and show the screen; `factId` is highlighted (a link from "Использованы факты"). */
    async show(factId = null) {
      highlight = factId;
      if (factId) {
        mem.query.text = "";
        mem.query.kind = "";
        $("memory-search").value = "";
        kindSel.value = "";
      }
      await act(() => mem.load());
    },
    /** Re-read the candidate count (badge). */
    async refreshCount() {
      try {
        onCount?.(await mem.refreshCandidates());
        if (!$("memory-view").hidden) render();
      } catch {
        // the daemon is down: the chat shows that
      }
    },
  };
}
