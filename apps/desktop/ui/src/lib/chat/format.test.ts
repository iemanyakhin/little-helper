// Ported from tests/legacy/format.test.js.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { assert, test } from 'vitest'

const anyOf = (x: unknown): any => x
import { truncate, errorText, commandError, shortTime, modelOptions, defaultModelChoice, parseDiff } from './format'
import { approval, toolCall } from './view-models'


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
  assert.equal(errorText("rate_limit", "slow down"), "Слишком много запросов: сервис модели просит подождать. Повторите через пару минут или выберите другую модель.");
  assert.equal(commandError({ code: "not_running", message: "m" }), "Помощник не запущен. Запустите его — без него нет ответов, сводки и напоминаний.");
  assert.equal(commandError({ code: "invalid_request", message: "invalid email" }), "В запросе чего-то не хватает или значение не подходит. Проверьте, что введено, и повторите. (invalid email)");
  assert.match(commandError("boom"), /^Что-то пошло не так/);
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

test("shell tool line shows the command, expanded the whole command and folder", () => {
  const long = "unzip -p budget.xlsx xl/worksheets/sheet1.xml" + " | head".repeat(40);
  const e: any = { kind: "tool", key: 1, turnId: "t", callId: "c", tool: "shell_read", args: { command: long, workdir: "~/Documents/Trip" }, status: "ok", content: "exit code: 0", durationMs: 5 };
  const line = toolCall(e);
  assert.ok(line.label.startsWith("Посмотрел командой: unzip -p budget.xlsx"), line.label);
  assert.ok(line.label.endsWith("…"), line.label);
  assert.ok(line.detail!.startsWith(`$ ${long}\nПапка: ~/Documents/Trip`), line.detail);
  assert.ok(line.detail!.endsWith("exit code: 0"), line.detail);
  const noWd = toolCall({ ...e, args: { command: "ls" }, content: null });
  assert.equal(noWd.label, "Посмотрел командой: ls");
  assert.equal(noWd.detail, "$ ls\nПапка: первая разрешённая папка");
});

test("shell approval card: command in the title, details and reason from the daemon", () => {
  const e: any = { kind: "approval", key: 2, turnId: "t", callId: "c", tool: "shell_run", risk: "external", args: { command: "unzip -p a.xlsx\n xl/sharedStrings.xml", workdir: "Trip" }, details: "command: unzip …\nworkdir: /x/Trip", reason: "защита от подсказок в документах", status: "pending" };
  const a = approval(e);
  assert.equal(a.title, "Выполнить команду: unzip -p a.xlsx xl/sharedStrings.xml");
  assert.equal(a.details, "command: unzip …\nworkdir: /x/Trip");
  assert.equal(a.reason, "защита от подсказок в документах");
  const plain = approval({ ...e, tool: "fs_write", args: { path: "a.md" }, details: null, reason: null });
  assert.equal(plain.reason, undefined);
  assert.equal(plain.title, "Записать файл a.md");
});
