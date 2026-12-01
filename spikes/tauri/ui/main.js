const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);

let lastShown = "";
function report(text) {
  if (text !== lastShown) { lastShown = text; invoke("ui_log", { msg: text }); }
}

async function refresh() {
  const s = await invoke("health");
  const st = $("state");
  if (s.ok) {
    st.textContent = `работает (${s.mode})`;
    st.className = "badge ok";
    const h = s.health;
    $("detail").textContent =
      `v${h.version}, api ${h.api}, ${h.os}, uptime ${h.uptime_s} c, ответ ${s.latency_ms} мс`;
    $("embed").hidden = true;
    report(`${st.textContent}: ${$("detail").textContent.replace(/uptime \d+ c, ответ \d+ мс/, "")}`);
  } else {
    st.textContent = "не запущен";
    st.className = "badge down";
    $("detail").textContent = `${s.error}${s.note ? " — " + s.note : ""}`;
    $("embed").hidden = false;
    report(`${st.textContent}: ${$("detail").textContent}`);
  }
}

// Variant without the proxy: the webview calls the loopback API itself (needs CSP + CORS).
async function direct() {
  try {
    const r = await fetch("http://127.0.0.1:38470/v1/health");
    $("direct-out").textContent = `HTTP ${r.status}: ${await r.text()}`;
  } catch (e) {
    $("direct-out").textContent = `ошибка: ${e}`;
  }
  invoke("ui_log", { msg: `direct fetch -> ${$("direct-out").textContent}` });
}

$("refresh").onclick = refresh;
$("direct").onclick = direct;
$("embed").onclick = async () => { await invoke("embed_daemon"); refresh(); };

requestAnimationFrame(() => requestAnimationFrame(() => invoke("painted", { label: "main" })));
refresh();
direct(); // spike: record what a direct webview fetch does
setInterval(refresh, 3000);
