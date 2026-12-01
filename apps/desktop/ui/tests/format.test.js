import { test } from "node:test";
import assert from "node:assert/strict";
import { truncate, toolLine, errorText, commandError, shortTime, modelOptions } from "../format.js";
import { S } from "../strings.js";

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
