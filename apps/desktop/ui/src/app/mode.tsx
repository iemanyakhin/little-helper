import { createContext, use, useEffect, useRef, useSyncExternalStore, type ReactNode } from 'react'
import { toast } from '@/components/ui/toast'
import { invoke, type SettingsView } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { t } from '@/strings'
import { persisted, type Store } from '@/lib/store'

// Simple / Extended mode (docs/design/ui-research.md §5): one global switch, Simple by
// default; Extended only adds elements. Approvals never depend on the mode. The mode lives in
// the daemon settings (`ui.mode`, add-ui-modes); the local copy only avoids a flash at start.
export const MODES = ['simple', 'extended'] as const
export type Mode = (typeof MODES)[number]

export const createModeStore = () => persisted<Mode>('lh.mode', MODES, 'simple')

const ModeContext = createContext<Store<Mode> | null>(null)

export function ModeProvider({ store, children }: { store: Store<Mode>; children: ReactNode }) {
  return <ModeContext value={store}>{children}</ModeContext>
}

export function useMode(): [Mode, (m: Mode) => void] {
  const store = use(ModeContext)
  if (!store) throw new Error('useMode outside ModeProvider')
  const mode = useSyncExternalStore(store.subscribe, store.get)
  return [mode, store.set]
}

/** Renders its children only in Extended mode (nothing is mounted in Simple mode). */
export function Extended({ children }: { children: ReactNode }) {
  const [mode] = useMode()
  return mode === 'extended' ? children : null
}

const isMode = (v: unknown): v is Mode => MODES.includes(v as Mode)

/**
 * Keep the mode in step with `ui.mode` in the daemon settings: the settings value wins when it
 * arrives or changes; every local change (header, Settings page, ⌘K) is written back with
 * `set_ui_mode`.
 */
export function useModeSync(settings: SettingsView, setSettings: (s: SettingsView) => void) {
  const store = use(ModeContext)
  if (!store) throw new Error('useModeSync outside ModeProvider')
  const remote = (settings.values?.ui as { mode?: unknown } | undefined)?.mode
  const saved = useRef<Mode | null>(null)
  useEffect(() => {
    if (!isMode(remote)) return
    saved.current = remote
    store.set(remote)
  }, [remote, store])
  useEffect(
    () =>
      store.subscribe(() => {
        const m = store.get()
        if (m === saved.current) return
        saved.current = m
        invoke('set_ui_mode', { mode: m }).then(setSettings, (e) =>
          toast({ title: t.modeSaveFailed, description: commandError(e) }),
        )
      }),
    [store, setSettings],
  )
}
