// Quick ask send logic (pure; unit-tested with `node --test`). `invoke` is the app command call.

/**
 * Send `text` as a new thread with the default model. Without a default model nothing is sent
 * (spec: First-run default model): returns `{ needsModel: true }`; otherwise `{ sent }`.
 */
export async function quickSend(text, invoke) {
  const settings = await invoke("get_settings");
  if (!settings?.default_model) return { needsModel: true };
  const sent = await invoke("send_message", { threadId: null, text, model: null });
  return { sent };
}
