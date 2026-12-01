// Send logic for new threads (pure; unit-tested with `node --test`). `invoke` is the app
// command call; `follow(threadId)` starts streaming the thread into the window and resolves once
// the daemon has subscribed it.

/**
 * Start a new thread with `text` so its first answer streams from the first delta
 * (add-memory-ui 1.6): create the thread, follow it, then send. Returns the `send_message`
 * result (`{thread, seq}`).
 */
export async function startThread(text, model, invoke, follow) {
  const thread = await invoke("create_thread", { text });
  await follow(thread.id);
  return invoke("send_message", { threadId: thread.id, text, model });
}

/**
 * Send `text` as a new thread with the default model. Without a default model nothing is sent
 * (spec: First-run default model): returns `{ needsModel: true }`; otherwise `{ sent }`.
 */
export async function quickSend(text, invoke, follow = async () => {}) {
  const settings = await invoke("get_settings");
  if (!settings?.default_model) return { needsModel: true };
  const sent = await startThread(text, null, invoke, follow);
  return { sent };
}
