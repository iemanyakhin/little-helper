// Ported from tests/legacy/stream.test.js (desktop-app scenarios on the view state).
/* eslint-disable @typescript-eslint/no-explicit-any */
import { assert, test } from 'vitest'
import * as stream from './stream'

let seq = 0;
const ev = (type: string, fields: Record<string, unknown> = {}): any => ({ event: { seq: ++seq, ts: "", type, ...fields } });
const delta = (turn_id: string, text: string): any => ({ delta: { turn_id, text } });

function run(items: any[], state = stream.initial("th")) {
  for (const i of items) stream.apply(state, i);
  return state;
}

test("streamed answer", () => {
  seq = 0;
  const s = run([
    ev("user_message", { text: "Привет" }),
    ev("turn_started", { turn_id: "t1", model: "fake/echo", user_seq: 1 }),
    delta("t1", "При"),
  ]);
  assert.ok(stream.running(s));
  let a: any = s.entries.at(-1);
  assert.equal(a.kind, "assistant");
  assert.equal(a.text, "При");
  assert.ok(a.streaming, "shown while streaming");
  stream.apply(s, delta("t1", "вет!"));
  assert.equal((s.entries.at(-1) as any).text, "Привет!", "appears incrementally");
  stream.apply(s, ev("assistant_message", { turn_id: "t1", text: "Привет!", partial: false }));
  stream.apply(s, ev("turn_finished", { turn_id: "t1", stop_reason: "end_turn", usage: {} }));
  a = s.entries.at(-1);
  assert.equal(s.entries.filter((e) => e.kind === "assistant").length, 1, "deltas and message merge");
  assert.equal(a.streaming, false);
  assert.equal(a.partial, false);
  assert.ok(!stream.running(s));
  assert.equal(stream.lastAnswer(s), "Привет!");
});

test("stop", () => {
  seq = 0;
  const s = run([
    ev("user_message", { text: "slow" }),
    ev("turn_started", { turn_id: "t1", model: "m", user_seq: 1 }),
    delta("t1", "partial"),
  ]);
  assert.ok(stream.running(s), "Stop is offered while a turn runs");
  run(
    [
      ev("assistant_message", { turn_id: "t1", text: "partial", partial: true }),
      ev("turn_stopped", { turn_id: "t1" }),
    ],
    s,
  );
  assert.ok(!stream.running(s));
  const a: any = s.entries.find((e) => e.kind === "assistant");
  assert.equal(a.text, "partial", "the partial answer stays visible");
  assert.ok(a.stopped && a.partial, "and is marked as stopped");
  assert.equal(s.entries.at(-1)!.kind, "stopped");
});

test("approval card states", () => {
  seq = 0;
  const s = run([
    ev("user_message", { text: "write:hi" }),
    ev("turn_started", { turn_id: "t1", model: "m", user_seq: 1 }),
    ev("tool_call", { turn_id: "t1", call_id: "c1", tool: "fs_write", args: { path: "a" } }),
    ev("approval_requested", {
      turn_id: "t1",
      call_id: "c1",
      tool: "fs_write",
      args: { path: "a" },
      risk: "write",
      details: "+ hi",
    }),
  ]);
  const card: any = s.entries.find((e) => e.kind === "approval");
  assert.equal(card.status, "pending");
  assert.equal(card.risk, "write");
  assert.equal(card.details, "+ hi");
  assert.deepEqual(stream.pendingApprovals(s), [card]);
  const tool: any = s.entries.find((e) => e.kind === "tool");
  assert.equal(tool.status, "awaiting_approval");
  run(
    [
      ev("approval_resolved", { turn_id: "t1", call_id: "c1", tool: "fs_write", decision: "allow" }),
      ev("tool_result", { turn_id: "t1", call_id: "c1", tool: "fs_write", content: "ok", duration_ms: 3 }),
    ],
    s,
  );
  assert.equal(card.status, "allow", "the card shows the resolution");
  assert.equal(tool.status, "ok");
  assert.deepEqual(stream.pendingApprovals(s), []);
  // the chat continues
  run([delta("t1", "written"), ev("turn_finished", { turn_id: "t1", stop_reason: "end_turn", usage: {} })], s);
  assert.equal(stream.lastAnswer(s), "written");

  // denied and cancelled cards; pending ones survive a reopen (journal replay)
  seq = 0;
  const events = [
    ev("user_message", { text: "x" }),
    ev("turn_started", { turn_id: "t2", model: "m", user_seq: 1 }),
    ev("approval_requested", { turn_id: "t2", call_id: "a", tool: "send", args: {}, risk: "external" }),
    ev("approval_resolved", { turn_id: "t2", call_id: "a", tool: "send", decision: "deny" }),
    ev("approval_requested", { turn_id: "t2", call_id: "b", tool: "send", args: {}, risk: "external" }),
  ].map((i) => i.event);
  const reopened = stream.fromEvents("th", events);
  const [a, b]: any[] = reopened.entries.filter((e) => e.kind === "approval");
  assert.equal(a.status, "deny");
  assert.equal(b.status, "pending", "pending approvals are shown after reopening");
  stream.apply(reopened, { event: { seq: 99, type: "turn_failed", turn_id: "t2", class: "limit", message: "m" } });
  assert.equal(b.status, "cancelled");
});

test("resume without duplicates", () => {
  seq = 0;
  const journal = [
    ev("user_message", { text: "one" }),
    ev("turn_started", { turn_id: "t1", model: "m", user_seq: 1 }),
    ev("assistant_message", { turn_id: "t1", text: "echo: one", partial: false }),
  ];
  const s = run(journal);
  // the stream breaks, then resumes from the last seq; the daemon may resend the last event
  stream.apply(s, { reconnecting: { error: "the daemon closed the stream" } });
  assert.equal(s.connection, "reconnecting");
  run([journal[2], ev("turn_finished", { turn_id: "t1", stop_reason: "end_turn", usage: {} })], s);
  assert.equal(s.connection, "ok");
  assert.equal(s.entries.filter((e) => e.kind === "assistant").length, 1);
  assert.equal(s.entries.filter((e) => e.kind === "user").length, 1);
  assert.equal(s.lastSeq, 4);
  // a delta of a turn whose start we have not seen is ignored
  stream.apply(s, delta("other", "x"));
  assert.equal(s.entries.length, 2);
});

test("errors are shown with their class", () => {
  seq = 0;
  const s = run([
    ev("user_message", { text: "hi" }),
    ev("turn_started", { turn_id: "t1", model: "m", user_seq: 1 }),
    ev("turn_failed", { turn_id: "t1", class: "auth", message: "no key" }),
  ]);
  const e: any = s.entries.at(-1);
  assert.equal(e.kind, "error");
  assert.equal(e.errorClass, "auth");
  assert.ok(!stream.running(s));
});

test("approval_requested before tool_result: the tool line follows the approval card", () => {
  seq = 0;
  const order = (st: stream.ThreadView) => st.entries.map((e) => e.kind);
  const s = run([
    ev("user_message", { text: "write:hi" }),
    ev("turn_started", { turn_id: "t1", model: "m", user_seq: 1 }),
    ev("tool_call", { turn_id: "t1", call_id: "c1", tool: "fs_write", args: { path: "a" } }),
  ]);
  assert.deepEqual(order(s), ["user", "tool"]);
  assert.equal((s.entries[1] as any).status, "running");
  stream.apply(
    s,
    ev("approval_requested", { turn_id: "t1", call_id: "c1", tool: "fs_write", args: {}, risk: "write" }),
  );
  assert.deepEqual(order(s), ["user", "approval", "tool"], "the card comes before the tool line");
  assert.equal((s.entries[2] as any).status, "awaiting_approval", "not shown as running before approval");
  run(
    [
      ev("approval_resolved", { turn_id: "t1", call_id: "c1", tool: "fs_write", decision: "allow" }),
      ev("tool_result", { turn_id: "t1", call_id: "c1", tool: "fs_write", content: "ok", duration_ms: 25 }),
      ev("assistant_message", { turn_id: "t1", text: "done", partial: false }),
      ev("turn_finished", { turn_id: "t1", stop_reason: "end_turn", usage: {} }),
    ],
    s,
  );
  assert.deepEqual(order(s), ["user", "approval", "tool", "assistant"]);
  assert.equal(s.entries.filter((e) => e.kind === "tool").length, 1, "updated in place");
  assert.equal((s.entries[2] as any).status, "ok");
  assert.equal((s.entries[2] as any).durationMs, 25);

  // journal replay (reopening the thread) gives the same order; a denied call is not "running"
  seq = 0;
  const events = [
    ev("user_message", { text: "x" }),
    ev("turn_started", { turn_id: "t2", model: "m", user_seq: 1 }),
    ev("tool_call", { turn_id: "t2", call_id: "a", tool: "fs_write", args: {} }),
    ev("approval_requested", { turn_id: "t2", call_id: "a", tool: "fs_write", args: {}, risk: "write" }),
    ev("approval_resolved", { turn_id: "t2", call_id: "a", tool: "fs_write", decision: "deny" }),
  ].map((i) => i.event);
  const r = stream.fromEvents("th", events);
  assert.deepEqual(order(r), ["user", "approval", "tool"]);
  assert.equal((r.entries[2] as any).status, "cancelled");
  // a tool call without approval keeps its place
  stream.apply(r, { event: { seq: 10, type: "tool_call", turn_id: "t2", call_id: "b", tool: "fs_read", args: {} } });
  assert.deepEqual(order(r), ["user", "approval", "tool", "tool"]);
});

test("entry keys stay stable across reordering and commit", () => {
  seq = 0;
  const s = run([
    ev("user_message", { text: "x" }),
    ev("turn_started", { turn_id: "t1", model: "m" }),
    ev("tool_call", { turn_id: "t1", call_id: "c1", tool: "fs_write", args: {} }),
  ]);
  const toolKey = s.entries[1].key;
  stream.apply(s, ev("approval_requested", { turn_id: "t1", call_id: "c1", tool: "fs_write", args: {}, risk: "write" }));
  assert.equal(s.entries[2].key, toolKey, "the tool line keeps its key below the card");
  stream.apply(s, delta("t1", "a"));
  const draftKey = s.entries.at(-1)!.key;
  stream.apply(s, ev("assistant_message", { turn_id: "t1", text: "ab", partial: false }));
  assert.equal(s.entries.at(-1)!.key, draftKey, "the draft becomes the committed answer");
  assert.equal(new Set(s.entries.map((e) => e.key)).size, s.entries.length);
});

test("action_done becomes a done entry; action_undone marks it; batch and project reach the card", () => {
  seq = 0;
  const s = run([
    ev("turn_started", { turn_id: "t1", model: "m" }),
    ev("action_done", { turn_id: "t1", call_id: "c1", tool: "task_add", summary: "Добавил дело", undo_id: "u1", expires_at: "2099-01-01T00:00:00Z" }),
    ev("action_done", { turn_id: "t1", call_id: "c2", tool: "memory_remember", summary: "Уже помню" }),
    ev("approval_requested", { turn_id: "t1", call_id: "c3", tool: "fs_write", args: {}, risk: "write", batch: { id: "b", size: 2 }, project: "Отчёт" }),
    ev("approval_requested", { turn_id: "t1", call_id: "c4", tool: "fs_write", args: {}, risk: "write", batch: { id: "b", size: 1 } }),
  ]);
  const [d1, d2] = s.entries.filter((e): e is stream.DoneEntry => e.kind === "done");
  assert.equal(stream.undoable(d1), true);
  assert.equal(stream.undoable(d2), false, "no undo id: nothing to undo");
  assert.equal(stream.undoable(d1, Date.parse("2100-01-01T00:00:00Z")), false, "expired");
  stream.apply(s, ev("action_undone", { undo_id: "u1", call_id: "c1", summary: "Добавил дело" }));
  assert.equal(d1.undone, true);
  assert.equal(stream.undoable(d1), false);
  const cards = s.entries.filter((e): e is stream.ApprovalEntry => e.kind === "approval");
  assert.deepEqual(cards[0].batch, { id: "b", size: 2 });
  assert.equal(cards[0].project, "Отчёт");
  assert.equal(cards[1].batch, null, "a batch of one is a plain card");
  stream.apply(s, ev("approval_resolved", { turn_id: "t1", call_id: "c3", tool: "fs_write", decision: "allow_project" }));
  assert.equal(cards[0].status, "allow_project");
});
