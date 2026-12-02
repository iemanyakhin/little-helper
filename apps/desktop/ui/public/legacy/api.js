// The app commands (Rust side, see src-tauri/src/lib.rs). The webview has no network access to
// the daemon; everything goes through these.
const T = window.__TAURI__;

export const invoke = (cmd, args) => T.core.invoke(cmd, args);

/** Follow a thread after `after`; `onItem` gets {event}|{delta}|{reconnecting}. */
export function follow(threadId, after, onItem) {
  const ch = new T.core.Channel();
  ch.onmessage = onItem;
  return invoke("follow", { threadId, after, onEvent: ch });
}

export const unfollow = () => invoke("unfollow");

/** Listen to an app event on this window. */
export const listen = (name, cb) => T.event.listen(name, (e) => cb(e.payload));
