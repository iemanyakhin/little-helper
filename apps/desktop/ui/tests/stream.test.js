// UI logic tests (design §9, tasks 3.6): `node --test apps/desktop/ui/tests`.
import { test } from "node:test";
import assert from "node:assert/strict";
import * as stream from "../stream.js";

let seq = 0;
const ev = (type, fields = {}) => ({ event: { seq: ++seq, ts: "", type, ...fields } });
const delta = (turn_id, text) => ({ delta: { turn_id, text } });

function run(items, state = stream.initial("th")) {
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
  let a = s.entries.at(-1);
  assert.equal(a.kind, "assistant");
  assert.equal(a.text, "При");
  assert.ok(a.streaming, "shown while streaming");
  stream.apply(s, delta("t1", "вет!"));
  assert.equal(s.entries.at(-1).text, "Привет!", "appears incrementally");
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
  const a = s.entries.find((e) => e.kind === "assistant");
  assert.equal(a.text, "partial", "the partial answer stays visible");
  assert.ok(a.stopped && a.partial, "and is marked as stopped");
  assert.equal(s.entries.at(-1).kind, "stopped");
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
  const card = s.entries.find((e) => e.kind === "approval");
  assert.equal(card.status, "pending");
  assert.equal(card.risk, "write");
  assert.equal(card.details, "+ hi");
  assert.deepEqual(stream.pendingApprovals(s), [card]);
  const tool = s.entries.find((e) => e.kind === "tool");
  assert.equal(tool.status, "running");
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
  const [a, b] = reopened.entries.filter((e) => e.kind === "approval");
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
  const e = s.entries.at(-1);
  assert.equal(e.kind, "error");
  assert.equal(e.errorClass, "auth");
  assert.ok(!stream.running(s));
});
