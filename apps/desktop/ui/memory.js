// Memory screen state and actions (pure: no DOM; unit-tested with `node --test`).
//
// `invoke` is the app command call (see api.js): memory_list, memory_get, memory_update,
// memory_forget, memory_erase, memory_candidates, memory_accept, memory_reject. `openThread`
// shows a thread in the chat (the source link).

/** Fact kinds in display order. */
export const KINDS = ["preference", "fact", "person", "rule", "other"];

/** Facts matching the search text (case-insensitive, also in entities) and kind ("" = all). */
export function filterFacts(facts, { text = "", kind = "" } = {}) {
  const q = text.trim().toLocaleLowerCase();
  return facts.filter((f) => {
    if (kind && f.kind !== kind) return false;
    if (!q) return true;
    return (
      f.text.toLocaleLowerCase().includes(q) ||
      (f.entities ?? []).some((e) => e.toLocaleLowerCase().includes(q))
    );
  });
}

/** Where a fact or candidate came from: `{threadId, seq}` for a thread, null when manual. */
export function sourceOf(item) {
  const s = item?.source;
  return s && s.type === "thread" ? { threadId: s.thread_id, seq: s.seq } : null;
}

/** Name of the MCP client that proposed a candidate (spec: memory-mcp-server), or null. */
export function mcpClientOf(item) {
  const s = item?.source;
  return s && s.type === "mcp" ? s.client : null;
}

/** "DD.MM.YYYY" of an RFC 3339 timestamp in local time. */
export function shortDate(ts) {
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return "";
  const pad = (n) => String(n).padStart(2, "0");
  return `${pad(d.getDate())}.${pad(d.getMonth() + 1)}.${d.getFullYear()}`;
}

/** Validity period of one version, e.g. "01.11.2026 – 20.11.2026" or "с 20.11.2026". */
export function validity(f, S) {
  return f.valid_to
    ? `${shortDate(f.valid_from)} – ${shortDate(f.valid_to)}`
    : `${S.memorySince} ${shortDate(f.valid_from)}`;
}

/** The "Использованы факты (N)" line. */
export function usedFactsLabel(ids, S) {
  return `${S.usedFacts} (${ids.length})`;
}

/**
 * Texts of facts used by an answer, resolved lazily (on expand) through `memory_get`:
 * `[{id, text, missing}]` in the given order; an erased fact is `missing`.
 */
export async function resolveFacts(ids, invoke) {
  return Promise.all(
    ids.map(async (id) => {
      try {
        const d = await invoke("memory_get", { id });
        return { id, text: d.fact.text, current: !d.fact.valid_to, missing: false };
      } catch {
        return { id, text: null, current: false, missing: true };
      }
    }),
  );
}

/** What the `memory_remember` approval card shows: the fact text and its kind label. */
export function rememberCard(args, S) {
  const kind = typeof args?.kind === "string" && args.kind ? args.kind : "fact";
  return { text: String(args?.text ?? ""), kind: S.kind[kind] ?? kind };
}

/** Memory screen controller. */
export function createMemory(invoke, { openThread } = {}) {
  const m = {
    facts: [],
    candidates: [],
    query: { text: "", kind: "" },
    /** History by fact id (oldest first), loaded on demand. */
    history: {},
    error: null,

    async load() {
      [m.facts, m.candidates] = await Promise.all([
        invoke("memory_list"),
        invoke("memory_candidates"),
      ]);
      return m;
    },

    async refreshCandidates() {
      m.candidates = await invoke("memory_candidates");
      return m.candidates.length;
    },

    /** Facts shown with the current search and filter. */
    visible() {
      return filterFacts(m.facts, m.query);
    },

    pendingCount() {
      return m.candidates.length;
    },

    async showHistory(id) {
      const d = await invoke("memory_get", { id });
      m.history[id] = d.history;
      return d.history;
    },

    /** Edit text or kind: the list shows the new version; its history has the old one. */
    async edit(id, { text, kind } = {}) {
      const f = await invoke("memory_update", { id, update: { text, kind } });
      delete m.history[id];
      await m.reload();
      await m.showHistory(f.id);
      return f;
    },

    async setPinned(id, pinned) {
      const f = await invoke("memory_update", { id, update: { pinned } });
      replace(id, f);
      return f;
    },

    async setPrivate(id, priv) {
      const f = await invoke("memory_update", { id, update: { private: priv } });
      replace(id, f);
      return f;
    },

    async forget(id) {
      await invoke("memory_forget", { id });
      m.facts = m.facts.filter((f) => f.id !== id);
    },

    /** Erase for good; the window calls this only after the confirmation dialog. */
    async erase(id) {
      await invoke("memory_erase", { id });
      m.facts = m.facts.filter((f) => f.id !== id);
      delete m.history[id];
    },

    /** Accept a candidate (text editable before accepting). */
    async accept(candidateId, text) {
      const c = m.candidates.find((x) => x.id === candidateId);
      const edited = text !== undefined && text.trim() && text.trim() !== c?.text ? text.trim() : null;
      const f = await invoke("memory_accept", { id: candidateId, text: edited });
      await m.load();
      return f;
    },

    async reject(candidateId) {
      await invoke("memory_reject", { id: candidateId });
      m.candidates = m.candidates.filter((x) => x.id !== candidateId);
    },

    /** Open the source thread of a fact or candidate in the chat; false when it is manual. */
    openSource(item) {
      const s = sourceOf(item);
      if (!s || !openThread) return false;
      openThread(s.threadId, s.seq);
      return true;
    },

    async reload() {
      m.facts = await invoke("memory_list");
    },
  };

  function replace(id, f) {
    m.facts = m.facts.map((x) => (x.id === id ? f : x));
  }

  return m;
}
