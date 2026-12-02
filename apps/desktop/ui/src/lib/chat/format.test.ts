// Ported from tests/legacy/format.test.js.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { assert, test } from 'vitest'

const anyOf = (x: unknown): any => x
import { truncate, errorText, commandError, shortTime, modelOptions, defaultModelChoice, parseDiff } from './format'
import { toolCall } from './view-models'


test("truncate counts characters", () => {
  assert.equal(truncate("Привет", 10), "Привет");
  assert.equal(truncate("Привет", 4), "При…");
});

test("tool line is one collapsed line with status", () => {
  const e: any = { kind: "tool", key: 1, turnId: "t", callId: "c", tool: "fs_read", args: { path: "a" }, status: "ok", content: "текст", durationMs: 12 };
  const line = toolCall(e);
  assert.equal(line.label, "Прочитал файл");
  assert.equal(line.name, "fs_read");
  assert.equal(line.summary, "готово · 12 мс");
  assert.equal(line.args, '{"path":"a"}');
  assert.equal(line.detail, "текст");
  assert.equal(line.status, "done");
  assert.equal(toolCall({ ...e, status: "awaiting_approval", durationMs: null }).summary, "ждёт разрешения");
  assert.equal(toolCall({ ...e, status: "awaiting_approval" }).status, "waiting");
});

test("error text carries the class", () => {
  assert.equal(errorText("rate_limit", "slow down"), "[rate_limit] slow down");
  assert.equal(commandError({ code: "not_running", message: "m" }), "[not_running] m");
  assert.equal(commandError("boom"), "boom");
});

test("short time", () => {
  const now = new Date(2026, 11, 1, 15, 0);
  assert.equal(shortTime(new Date(2026, 11, 1, 9, 5).toISOString(), now), "09:05");
  assert.equal(shortTime(new Date(2026, 10, 30, 9, 5).toISOString(), now), "30.11 09:05");
  assert.equal(shortTime("nope", now), "");
});

test("model options from providers and catalogs", () => {
  const opts = modelOptions(anyOf({
    providers: [
      { id: "chatgpt", key: "signed_in", models: [], catalog: [{ id: "gpt-6-luna", display_name: "Luna" }] },
      { id: "openai", key: "missing", models: ["gpt-5", "gpt-5"] },
    ],
  }));
  assert.deepEqual(
    opts.map((o) => o.value),
    ["chatgpt/gpt-6-luna", "openai/gpt-5"],
  );
});

test("default model chooser: usable models first, the first one preselected", () => {
  const { options, selected } = defaultModelChoice(anyOf({
    providers: [
      { id: "openai", key: "missing", models: ["gpt-5"] },
      { id: "kimi", key: "ok", models: ["kimi-k3"] },
      { id: "chatgpt", key: "signed_in", models: [], catalog: [{ id: "gpt-6-luna", display_name: "Luna" }] },
      { id: "local", key: "not_needed", models: ["llama"] },
      { id: "x", key: "signed_out", models: ["y"] },
    ],
  }));
  assert.deepEqual(
    options.map((o) => [o.value, o.usable]),
    [
      ["kimi/kimi-k3", true],
      ["chatgpt/gpt-6-luna", true],
      ["local/llama", true],
      ["openai/gpt-5", false],
      ["x/y", false],
    ],
  );
  assert.equal(selected, "kimi/kimi-k3");
  const none = defaultModelChoice(anyOf({ providers: [{ id: "openai", key: "missing", models: ["gpt-5"] }] }));
  assert.equal(none.selected, null, "nothing preselected without a usable model");
  assert.equal(none.options.length, 1);
  assert.deepEqual(defaultModelChoice(null), { options: [], selected: null });
});

test("unified diff details become diff lines; other details stay text", () => {
  assert.deepEqual(parseDiff("--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n+new\n same\n"), [
    { kind: "del", text: "old" },
    { kind: "add", text: "new" },
    { kind: "ctx", text: "same" },
  ]);
  assert.equal(parseDiff("ls -la\nfolder: ~/x"), null);
  assert.equal(parseDiff(null), null);
});
