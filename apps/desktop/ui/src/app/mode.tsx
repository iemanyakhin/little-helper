import { createContext, use, useSyncExternalStore, type ReactNode } from 'react'
import { persisted, type Store } from '@/lib/store'

// Simple / Extended mode (docs/design/ui-research.md §5): one global switch, Simple by
// default; Extended only adds elements. Approvals never depend on the mode.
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
