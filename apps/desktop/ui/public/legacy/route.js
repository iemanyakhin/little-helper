// Hash routes the new UI shell (../index.html) uses to open a legacy screen
// (design-system spec: Desktop app serves the new UI). Pure, unit-tested.

/** "#thread=<id>" | "#memory" | "#new-thread" | "#choose-model" -> action, else null. */
export function parseHash(hash) {
  const h = String(hash ?? "").replace(/^#/, "");
  if (h.startsWith("thread=")) {
    const id = decodeURIComponent(h.slice("thread=".length));
    return id ? { kind: "thread", id } : null;
  }
  if (h === "memory" || h === "new-thread" || h === "choose-model") return { kind: h };
  return null;
}
