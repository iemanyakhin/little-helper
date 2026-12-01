const { invoke } = window.__TAURI__.core;
const q = document.getElementById("q");
q.addEventListener("keydown", async (e) => {
  if (e.key === "Enter" && q.value.trim()) {
    await invoke("capture", { text: q.value });
    q.value = "";
  } else if (e.key === "Escape") {
    await invoke("hide_capture");
  }
});
window.addEventListener("focus", () => q.focus());
requestAnimationFrame(() => invoke("painted", { label: "capture" }));
