// Small text helpers (pure; unit-tested with `node --test`).

/** Cut `s` to `n` characters with an ellipsis. */
export function truncate(s, n) {
  const chars = Array.from(String(s ?? ""));
  return chars.length > n ? chars.slice(0, n - 1).join("") + "…" : chars.join("");
}

/** Tool arguments on one line, at most 120 characters. */
export function compactArgs(args) {
  if (args === null || args === undefined) return "";
  const s = typeof args === "string" ? args : JSON.stringify(args);
  return truncate(s, 120);
}

/** One-line summary of a tool entry: `fs_read {"path":"a"} · готово · 12 мс`. */
export function toolLine(entry, strings) {
  const parts = [entry.tool];
  const a = compactArgs(entry.args);
  if (a) parts[0] += " " + a;
  parts.push(strings.toolStatus[entry.status] ?? entry.status);
  if (typeof entry.durationMs === "number") parts.push(`${entry.durationMs} мс`);
  return parts.join(" · ");
}

/** Error banner text with the error class, e.g. `[auth] no key`. */
export function errorText(errorClass, message) {
  return errorClass ? `[${errorClass}] ${message}` : String(message);
}

/** Error from a rejected command (`{code, message}`) or anything else. */
export function commandError(e) {
  if (e && typeof e === "object" && "code" in e) return errorText(e.code, e.message);
  return String(e);
}

/** "HH:MM" of an RFC 3339 timestamp in local time; the date too when not today. */
export function shortTime(ts, now = new Date()) {
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return "";
  const pad = (n) => String(n).padStart(2, "0");
  const hm = `${pad(d.getHours())}:${pad(d.getMinutes())}`;
  const sameDay =
    d.getFullYear() === now.getFullYear() &&
    d.getMonth() === now.getMonth() &&
    d.getDate() === now.getDate();
  return sameDay ? hm : `${pad(d.getDate())}.${pad(d.getMonth() + 1)} ${hm}`;
}

/** Model addresses offered in the picker: configured models and account catalogs. */
export function modelOptions(list) {
  const out = [];
  for (const p of list?.providers ?? []) {
    const ids = new Set();
    for (const m of p.catalog ?? []) {
      if (!ids.has(m.id)) out.push({ value: `${p.id}/${m.id}`, label: `${p.id}/${m.id}`, key: p.key });
      ids.add(m.id);
    }
    for (const m of p.models ?? []) {
      if (!ids.has(m)) out.push({ value: `${p.id}/${m}`, label: `${p.id}/${m}`, key: p.key });
      ids.add(m);
    }
  }
  return out;
}

/** Key states with which a provider's models can answer now. */
export const USABLE_KEYS = ["ok", "signed_in", "not_needed"];

/**
 * The first-run default model choice: usable models first (keeping their order), then the
 * rest marked `usable: false`; `selected` is the first usable model (null when there is none).
 */
export function defaultModelChoice(list) {
  const all = modelOptions(list).map((o) => ({ ...o, usable: USABLE_KEYS.includes(o.key) }));
  const options = [...all.filter((o) => o.usable), ...all.filter((o) => !o.usable)];
  return { options, selected: options.find((o) => o.usable)?.value ?? null };
}
