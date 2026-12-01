// Quick ask send logic (spec: desktop-app, First-run default model). Run: `node --test`.
// Ported from tests/legacy/quickask.test.js.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { assert, test } from 'vitest'
import { quickSend, startThread } from './quickask'


function fakeInvoke(settings: any) {
  const calls: any[] = [];
  const invoke: any = async (cmd: string, args: any) => {
    calls.push([cmd, args]);
    if (cmd === "get_settings") return settings;
    if (cmd === "create_thread") return { id: "th1", title: args.text };
    if (cmd === "send_message") return { thread: { id: args.threadId }, seq: 1 };
    throw new Error(`unexpected ${cmd}`);
  };
  return { invoke, calls };
}

test("quick_ask_without_default_model", async () => {
  const { invoke, calls } = fakeInvoke({ default_model: null });
  const r = await quickSend("Привет", invoke);
  assert.deepEqual(r, { needsModel: true }, "the window shows the choose-a-model prompt");
  assert.ok(!calls.some(([c]) => c === "send_message" || c === "create_thread"), "no request is sent");
});

test("quick ask with a default model sends a new thread", async () => {
  const { invoke, calls } = fakeInvoke({ default_model: "chatgpt/gpt-6-luna" });
  const followed: string[] = [];
  const r = await quickSend("Привет", invoke, async (id: string) => {
    calls.push(["follow", id]);
    followed.push(id);
  });
  assert.equal(r.sent!.thread.id, "th1");
  assert.deepEqual(followed, ["th1"]);
  assert.deepEqual(calls.at(-1), ["send_message", { threadId: "th1", text: "Привет", model: null }]);
});

test("new thread: create, follow, then send", async () => {
  const { invoke, calls } = fakeInvoke({});
  await startThread("Вопрос", "fake/echo", invoke, async (id: string) => void calls.push(["follow", id]));
  assert.deepEqual(
    calls.map(([c]: any) => c),
    ["create_thread", "follow", "send_message"],
    "the window follows before sending, so the first deltas are not missed",
  );
  assert.deepEqual(calls[2][1], { threadId: "th1", text: "Вопрос", model: "fake/echo" });
});
