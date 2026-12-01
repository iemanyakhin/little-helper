// Quick ask send logic (spec: desktop-app, First-run default model). Run: `node --test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { quickSend } from "../quickask.js";

function fakeInvoke(settings) {
  const calls = [];
  const invoke = async (cmd, args) => {
    calls.push([cmd, args]);
    if (cmd === "get_settings") return settings;
    if (cmd === "send_message") return { thread: { id: "th1" } };
    throw new Error(`unexpected ${cmd}`);
  };
  return { invoke, calls };
}

test("quick_ask_without_default_model", async () => {
  const { invoke, calls } = fakeInvoke({ default_model: null });
  const r = await quickSend("Привет", invoke);
  assert.deepEqual(r, { needsModel: true }, "the window shows the choose-a-model prompt");
  assert.ok(!calls.some(([c]) => c === "send_message"), "no request is sent");
});

test("quick ask with a default model sends a new thread", async () => {
  const { invoke, calls } = fakeInvoke({ default_model: "chatgpt/gpt-6-luna" });
  const r = await quickSend("Привет", invoke);
  assert.equal(r.sent.thread.id, "th1");
  assert.deepEqual(calls.at(-1), ["send_message", { threadId: null, text: "Привет", model: null }]);
});
