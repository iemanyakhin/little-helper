#!/usr/bin/env node
// Writes one thin entry page per screen (index.html = overview) and, with --single,
// a self-contained single-file prototype (inline CSS/JS) for publishing as an artifact.
// Reuses the v1 tokens and components: ../prototypes/tokens.css + ../prototypes/app.css.
//
//   node docs/design/prototypes-v2/build.mjs                                  # entry pages
//   node docs/design/prototypes-v2/build.mjs --single /tmp/lh-v2.html         # one file
//   node docs/design/prototypes-v2/build.mjs --single /tmp/x.html --screen chat
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const read = (f) => readFileSync(join(here, f), "utf8");
const screens = ["wizard", "today", "inbox", "chat", "projects", "project", "goals", "memory", "person", "search", "system", "settings", "states"];
const css = ["../prototypes/tokens.css", "../prototypes/app.css", "v2.css"];
const js = ["screens.js", "app.js"];

const page = (screen, body) => `<!doctype html>
<html lang="ru">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Little Helper — прототипы v2</title>
${body.head}
</head>
<body data-screen="${screen}">
<noscript>Прототипу нужен JavaScript.</noscript>
${body.scripts}
</body>
</html>
`;

const args = process.argv.slice(2);
const single = args.indexOf("--single");
if (single >= 0) {
  const out = args[single + 1];
  const si = args.indexOf("--screen");
  const screen = si >= 0 ? args[si + 1] : "overview";
  const safe = (s) => s.replace(/<\/(script|style)/gi, "<\\/$1");
  const html = page(screen, {
    head: `<style>\n${css.map((f) => safe(read(f))).join("\n")}\n</style>`,
    scripts: js.map((f) => `<script>\n${safe(read(f))}\n</script>`).join("\n"),
  });
  writeFileSync(out, html);
  console.log(`wrote ${out} (${(Buffer.byteLength(html) / 1024).toFixed(1)} KiB, start screen: ${screen})`);
} else {
  const linked = {
    head: css.map((f) => `<link rel="stylesheet" href="${f}">`).join("\n"),
    scripts: js.map((f) => `<script src="${f}"></script>`).join("\n"),
  };
  writeFileSync(join(here, "index.html"), page("overview", linked));
  for (const s of screens) writeFileSync(join(here, `${s}.html`), page(s, linked));
  console.log(`wrote index.html + ${screens.length} screen pages`);
}
