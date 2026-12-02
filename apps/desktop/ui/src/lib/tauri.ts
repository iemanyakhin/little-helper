// The Tauri bridge (withGlobalTauri). The webview never talks to lhd directly: all data
// goes through app commands on the Rust side (desktop-app spec, Daemon connection boundary).

interface TauriGlobal {
  core: { invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown> }
  event: { listen: (name: string, cb: (e: { payload: unknown }) => void) => Promise<() => void> }
}

export function tauri(): TauriGlobal | undefined {
  return (window as unknown as { __TAURI__?: TauriGlobal }).__TAURI__
}

/** Listen to an app event; a no-op outside Tauri (browser, tests). Returns an unsubscribe. */
export function listen(name: string, cb: (payload: unknown) => void): () => void {
  const T = tauri()
  if (!T) return () => {}
  let off: (() => void) | undefined
  let cancelled = false
  T.event.listen(name, (e) => cb(e.payload)).then((u) => {
    if (cancelled) u()
    else off = u
  })
  return () => {
    cancelled = true
    off?.()
  }
}

// Legacy screens (apps/desktop/ui/public/legacy, unchanged until A6) and the hash
// routes their main.js understands.
export const LEGACY = {
  chat: 'legacy/index.html',
  memory: 'legacy/index.html#memory',
  newChat: 'legacy/index.html#new-thread',
  chooseModel: 'legacy/index.html#choose-model',
  thread: (id: string) => `legacy/index.html#thread=${encodeURIComponent(id)}`,
} as const
