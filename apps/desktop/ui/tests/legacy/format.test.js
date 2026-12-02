import { test } from "node:test";
import assert from "node:assert/strict";
import {
  truncate,
  toolLine,
  errorText,
  commandError,
  shortTime,
  modelOptions,
  defaultModelChoice,
} from "../../public/legacy/format.js";
import { S } from "../../public/legacy/strings.js";

test("truncate counts characters", () => {
  assert.equal(truncate("Привет", 10), "Привет");
  assert.equal(truncate("Привет", 4), "При…");
});

test("tool line is one collapsed line with status", () => {
  const line = toolLine({ tool: "fs_read", args: { path: "a" }, status: "ok", durationMs: 12 }, S);
  assert.equal(line, 'fs_read {"path":"a"} · готово · 12 мс');
  assert.ok(!toolLine({ tool: "x", args: { t: "a\nb" }, status: "running" }, S).includes("\n"));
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
  const opts = modelOptions({
    providers: [
      { id: "chatgpt", key: "signed_in", models: [], catalog: [{ id: "gpt-6-luna", display_name: "Luna" }] },
      { id: "openai", key: "missing", models: ["gpt-5", "gpt-5"] },
    ],
  });
  assert.deepEqual(
    opts.map((o) => o.value),
    ["chatgpt/gpt-6-luna", "openai/gpt-5"],
  );
});

test("default model chooser: usable models first, the first one preselected", () => {
  const { options, selected } = defaultModelChoice({
    providers: [
      { id: "openai", key: "missing", models: ["gpt-5"] },
      { id: "kimi", key: "ok", models: ["kimi-k3"] },
      { id: "chatgpt", key: "signed_in", models: [], catalog: [{ id: "gpt-6-luna", display_name: "Luna" }] },
      { id: "local", key: "not_needed", models: ["llama"] },
      { id: "x", key: "signed_out", models: ["y"] },
    ],
  });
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
  const none = defaultModelChoice({ providers: [{ id: "openai", key: "missing", models: ["gpt-5"] }] });
  assert.equal(none.selected, null, "nothing preselected without a usable model");
  assert.equal(none.options.length, 1);
  assert.deepEqual(defaultModelChoice(null), { options: [], selected: null });
});
