import { createContext, use, useEffect, useSyncExternalStore, type ReactNode } from 'react'
import { persisted, type Store } from '@/lib/store'

export const THEMES = ['system', 'light', 'dark'] as const
export type Theme = (typeof THEMES)[number]

/** Saved under the key public/theme-init.js reads before the first paint. */
export const createThemeStore = () => persisted<Theme>('lh.theme', THEMES, 'system')

/** `data-theme` on <html>: absent for system, so tokens.css follows the OS. */
export function applyTheme(theme: Theme, root: HTMLElement = document.documentElement) {
  if (theme === 'system') delete root.dataset.theme
  else root.dataset.theme = theme
}

const ThemeContext = createContext<Store<Theme> | null>(null)

export function ThemeProvider({ store, children }: { store: Store<Theme>; children: ReactNode }) {
  const theme = useSyncExternalStore(store.subscribe, store.get)
  useEffect(() => applyTheme(theme), [theme])
  return <ThemeContext value={store}>{children}</ThemeContext>
}

export function useTheme(): [Theme, (t: Theme) => void] {
  const store = use(ThemeContext)
  if (!store) throw new Error('useTheme outside ThemeProvider')
  const theme = useSyncExternalStore(store.subscribe, store.get)
  return [theme, store.set]
}
