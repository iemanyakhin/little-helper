// memory-ui scenarios on the UI side (add-memory-ui 1.5). Run: `node --test`.
// The app commands are faked by an in-memory store with the daemon's versioning rules: an edit
// closes the old version and opens a new one; accepting a replacement closes the replaced fact.
// Ported from tests/legacy/memory.test.js (memory-ui scenarios on the screen's controller).
/* eslint-disable @typescript-eslint/no-explicit-any */
import { assert, test } from 'vitest'

const anyOf = (x: unknown): any => x
import { createMemory, filterFacts, resolveFacts, usedFactsLabel, rememberCard, validity, sourceOf, mcpClientOf } from './memory'
import * as stream from './chat/stream'


function fakeDaemon(): any {
  let n = 0;
  let clock = Date.parse("2026-11-01T10:00:00Z");
  const now = (): string => new Date((clock += 60_000)).toISOString();
  const facts = new Map<string, any>(); // id → fact (all versions)
  const candidates = new Map<string, any>();
  const calls: any[] = [];
  const fact = (text: string, extra: any = {}) => {
    const f: any = {
      id: `f${++n}`,
      text,
      kind: "fact",
      entities: [],
      valid_from: now(),
      valid_to: null,
      source: { type: "manual" },
      private: false,
      pinned: false,
      supersedes: null,
      superseded_by: null,
      ...extra,
    };
    facts.set(f.id, f);
    return f;
  };
  const supersede = (old: any, text: string, extra: any = {}) => {
    const f = fact(text, { kind: old.kind, supersedes: old.id, ...extra });
    old.valid_to = f.valid_from;
    old.superseded_by = f.id;
    return f;
  };
  const history = (id: string) => {
    let f = facts.get(id);
    while (f.supersedes) f = facts.get(f.supersedes);
    const out = [f];
    while (f.superseded_by) out.push((f = facts.get(f.superseded_by)));
    return out;
  };
  const notFound = () => Promise.reject({ code: "not_found", message: "no such fact" });
  const invoke: any = async (cmd: string, a: any = {}) => {
    calls.push([cmd, a]);
    switch (cmd) {
      case "memory_list":
        return [...facts.values()].filter((f) => !f.valid_to).reverse();
      case "memory_get":
        if (!facts.has(a.id)) return notFound();
        return { fact: facts.get(a.id), history: history(a.id) };
      case "memory_update": {
        let f = facts.get(a.id);
        if (a.update.text !== undefined || a.update.kind !== undefined) {
          f = supersede(f, a.update.text ?? f.text, { kind: a.update.kind ?? f.kind });
        }
        if (a.update.pinned !== undefined) f.pinned = a.update.pinned;
        if (a.update.private !== undefined) f.private = a.update.private;
        return f;
      }
      case "memory_candidates":
        return [...candidates.values()];
      case "memory_accept": {
        const c = candidates.get(a.id);
        candidates.delete(a.id);
        const text = a.text ?? c.text;
        const old = c.replaces && facts.get(c.replaces);
        return old && !old.valid_to
          ? supersede(old, text, { source: c.source })
          : fact(text, { source: c.source });
      }
      case "memory_reject":
        candidates.delete(a.id);
        return { rejected: a.id };
      default:
        throw new Error(`unexpected ${cmd}`);
    }
  };
  return { invoke, facts, candidates, calls, fact };
}

test("edit_from_the_screen", async () => {
  const d = fakeDaemon();
  const moscow = d.fact("Живёт в Москве");
  d.fact("Любит чай", { kind: "preference" });
  const mem = createMemory(d.invoke);
  await mem.load();
  const edited = await mem.edit(moscow.id, { text: "Живёт в Казани" });
  const texts = mem.visible().map((f) => f.text);
  assert.ok(texts.includes("Живёт в Казани"), "the list shows the new text");
  assert.ok(!texts.includes("Живёт в Москве"), "the old text is no longer current");
  const h: any = mem.history[edited.id];
  assert.deepEqual(
    h.map((v: any) => v.text),
    ["Живёт в Москве", "Живёт в Казани"],
    "the fact's history shows the old one",
  );
  assert.match(validity(h[0]), /^\d\d\.\d\d\.\d{4} – \d\d\.\d\d\.\d{4}$/, "with its period");
  assert.match(validity(h[1]), /^с \d\d\.\d\d\.\d{4}$/);
});

test("source_link", async () => {
  const d = fakeDaemon();
  const extracted = d.fact("Живёт в Казани", {
    source: { type: "thread", thread_id: "th-42", seq: 7 },
  });
  const manual = d.fact("Пишу отчёты по ГОСТ");
  const opened: any[] = [];
  const mem = createMemory(d.invoke, { openThread: (id, seq) => void opened.push([id, seq]) });
  await mem.load();
  const shown = mem.visible().find((f) => f.id === extracted.id)!;
  assert.ok(mem.openSource(shown), "an extracted fact has a source link");
  assert.deepEqual(opened, [["th-42", 7]], "the chat opens at the thread the fact came from");
  assert.equal(sourceOf(manual), null, "a manual fact shows «добавлено вручную» instead");
  assert.equal(mem.openSource(manual), false);
  assert.equal(opened.length, 1);
});

test("accept_a_replacement", async () => {
  const d = fakeDaemon();
  const moscow = d.fact("Живёт в Москве");
  d.candidates.set("c1", {
    id: "c1",
    text: "Живёт в Казани",
    kind: "fact",
    entities: [],
    private: false,
    source: { type: "thread", thread_id: "th-1", seq: 3 },
    replaces: moscow.id,
    replaces_text: "Живёт в Москве",
    created_at: "",
  });
  const mem = createMemory(d.invoke);
  await mem.load();
  assert.equal(mem.pendingCount(), 1, "the sidebar badge counts the candidate");
  const f = await mem.accept("c1", "Живёт в Казани с ноября");
  assert.deepEqual(d.calls.find(([c]: any) => c === "memory_accept")[1], {
    id: "c1",
    text: "Живёт в Казани с ноября",
  });
  assert.deepEqual(
    mem.visible().map((x) => x.text),
    ["Живёт в Казани с ноября"],
    "the new fact is current",
  );
  assert.equal(mem.pendingCount(), 0);
  const h = await mem.showHistory(f.id);
  const old = h.find((v: any) => v.id === moscow.id);
  assert.ok(old && old.valid_to, "the Moscow fact appears in its history");
  // accepting without changes sends no text; rejecting removes the candidate
  d.candidates.set("c2", { id: "c2", text: "Любит чай", kind: "preference", source: { type: "manual" } });
  d.candidates.set("c3", { id: "c3", text: "Не пьёт кофе", kind: "preference", source: { type: "manual" } });
  await mem.load();
  await mem.accept("c2", "Любит чай");
  assert.equal(d.calls.filter(([c]: any) => c === "memory_accept").at(-1)[1].text, null);
  await mem.reject("c3");
  assert.equal(mem.pendingCount(), 0);
});

test("facts_shown_under_an_answer", async () => {
  const d = fakeDaemon();
  const a = d.fact("Собаку зовут Шарик");
  const b = d.fact("Шарик любит морковку");
  let seq = 0;
  const ev = (type: string, f: any = {}): any => ({ seq: ++seq, ts: "", type, ...f });
  const view = stream.fromEvents("th", anyOf([
    ev("user_message", { text: "Что любит Шарик?" }),
    ev("turn_started", { turn_id: "t1", model: "m", user_seq: 1 }),
    ev("memory_context", { turn_id: "t1", fact_ids: [a.id, b.id] }),
    ev("tool_call", { turn_id: "t1", call_id: "c", tool: "time_now", args: {} }),
    ev("tool_result", { turn_id: "t1", call_id: "c", tool: "time_now", content: "now" }),
    ev("memory_context", { turn_id: "t1", fact_ids: [b.id] }),
    ev("assistant_message", { turn_id: "t1", text: "Морковку", partial: false }),
    ev("turn_finished", { turn_id: "t1", stop_reason: "end_turn", usage: {} }),
  ]));
  const answer = view.entries.find((e) => e.kind === "assistant");
  const ids = stream.usedFacts(view, answer);
  assert.equal(usedFactsLabel(ids), "Использованы факты (2)", "collapsed line");
  assert.equal(d.calls.length, 0, "nothing is resolved until expanded");
  const facts = await resolveFacts(ids, d.invoke);
  assert.deepEqual(
    facts.map((f) => f.text),
    ["Собаку зовут Шарик", "Шарик любит морковку"],
    "expanding lists both texts",
  );
  assert.deepEqual(facts.map((f) => f.id), [a.id, b.id], "with ids to link to the Memory screen");
  // an answer without memory_context has no line; an erased fact is marked missing
  const plain = stream.fromEvents("th", anyOf([
    { seq: 1, type: "user_message", text: "hi" },
    { seq: 2, type: "turn_started", turn_id: "t", model: "m" },
    { seq: 3, type: "assistant_message", turn_id: "t", text: "hi", partial: false },
  ]));
  assert.deepEqual(stream.usedFacts(plain, plain.entries[1]), []);
  const [gone] = await resolveFacts(["nope"], d.invoke);
  assert.ok(gone.missing);
});

test("the line goes under the last answer of the turn only", () => {
  const s = stream.fromEvents("th", anyOf([
    { seq: 1, type: "user_message", text: "x" },
    { seq: 2, type: "turn_started", turn_id: "t", model: "m" },
    { seq: 3, type: "memory_context", turn_id: "t", fact_ids: ["f1"] },
    { seq: 4, type: "assistant_message", turn_id: "t", text: "сначала", partial: false },
    { seq: 5, type: "assistant_message", turn_id: "t", text: "потом", partial: false },
  ]));
  const [first, last] = s.entries.filter((e) => e.kind === "assistant");
  assert.deepEqual(stream.usedFacts(s, first), []);
  assert.deepEqual(stream.usedFacts(s, last), ["f1"]);
});

test("search and kind filter", () => {
  const facts: any[] = [
    { id: "1", text: "Живёт в Казани", kind: "fact", entities: ["казань"] },
    { id: "2", text: "Любит чай", kind: "preference", entities: [] },
    { id: "3", text: "Сестру зовут Аня", kind: "person", entities: ["аня"] },
  ];
  assert.deepEqual(filterFacts(facts, { text: "казан" }).map((f) => f.id), ["1"]);
  assert.deepEqual(filterFacts(facts, { text: "АНЯ" }).map((f) => f.id), ["3"]);
  assert.deepEqual(filterFacts(facts, { kind: "preference" }).map((f) => f.id), ["2"]);
  assert.equal(filterFacts(facts, {}).length, 3);
});

test("pin, private, forget and erase", async () => {
  const d = fakeDaemon();
  const f = d.fact("Живёт в Казани");
  const mem = createMemory(d.invoke);
  await mem.load();
  const g = await mem.setPinned(f.id, true);
  assert.ok(g.pinned && mem.facts[0].pinned);
  await mem.setPrivate(f.id, true);
  assert.ok(mem.facts[0].private);
  const calls: any[] = [];
  const mem2 = createMemory(anyOf((async (c: any, a: any) => calls.push([c, a]))));
  mem2.facts = anyOf([{ id: "x" }, { id: "y" }]);
  await mem2.forget("x");
  await mem2.erase("y");
  assert.deepEqual(calls, [
    ["memory_forget", { id: "x" }],
    ["memory_erase", { id: "y" }],
  ]);
  assert.equal(mem2.facts.length, 0);
});

test("memory_remember approval card shows the fact text and kind", () => {
  assert.deepEqual(rememberCard({ text: "Не пьёт кофе", kind: "preference" }), {
    text: "Не пьёт кофе",
    kind: "предпочтение",
  });
  assert.equal(rememberCard({ text: "x" }).kind, "факт");
});

test("candidate proposed over MCP names its client (memory-mcp-server)", () => {
  const c: any = { source: { type: "mcp", client: "claude-code" } };
  assert.equal(mcpClientOf(c), "claude-code");
  assert.equal(sourceOf(c), null, "no thread to open");
  assert.equal(mcpClientOf(anyOf({ source: { type: "manual" } })), null);
});
