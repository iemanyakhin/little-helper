#!/usr/bin/env node
// Writes one thin entry page per screen (index.html = overview) and, with --single,
// a self-contained single-file prototype (inline CSS/JS) for publishing as an artifact.
//
//   node docs/design/prototypes/build.mjs                                # entry pages
//   node docs/design/prototypes/build.mjs --single /tmp/lh.html --screen today
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const read = (f) => readFileSync(join(here, f), "utf8");
const screens = ["today", "inbox", "next", "goals", "goal", "chat", "memory", "settings", "quick", "activity", "models", "permissions", "mcplog", "memdebug", "design"];

const page = (screen, body) => `<!doctype html>
<html lang="ru">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Little Helper — прототипы интерфейса v1</title>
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
    head: `<style>\n${safe(read("tokens.css"))}\n${safe(read("app.css"))}\n</style>`,
    scripts: `<script>\n${safe(read("screens.js"))}\n</script>\n<script>\n${safe(read("app.js"))}\n</script>`,
  });
  writeFileSync(out, html);
  console.log(`wrote ${out} (${(Buffer.byteLength(html) / 1024).toFixed(1)} KiB, start screen: ${screen})`);
} else {
  const linked = {
    head: '<link rel="stylesheet" href="tokens.css">\n<link rel="stylesheet" href="app.css">',
    scripts: '<script src="screens.js"></script>\n<script src="app.js"></script>',
  };
  writeFileSync(join(here, "index.html"), page("overview", linked));
  for (const s of screens) writeFileSync(join(here, `${s}.html`), page(s, linked));
  console.log(`wrote index.html + ${screens.length} screen pages`);
}
