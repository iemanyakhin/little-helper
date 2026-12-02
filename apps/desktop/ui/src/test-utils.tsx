import { render } from '@testing-library/react'
import type { ReactNode } from 'react'
import { ModeProvider, type Mode } from '@/app/mode'
import { ThemeProvider, THEMES, type Theme } from '@/app/theme'
import { TooltipProvider } from '@/components/ui/tooltip'
import { persisted, type Storage } from '@/lib/store'
import { MODES } from '@/app/mode'
import { App } from '@/app/App'
import { installFakeTauri, type FakeOptions } from '@/testing/fake-tauri'

/** In-memory storage that survives "reloads" (new stores over the same object). */
export function memoryStorage(): Storage & { data: Map<string, string> } {
  const data = new Map<string, string>()
  return {
    data,
    read: (k) => data.get(k) ?? null,
    write: (k, v) => (v === null ? data.delete(k) : data.set(k, v)),
  }
}

export function stores(storage: Storage = memoryStorage()) {
  return {
    themeStore: persisted<Theme>('lh.theme', THEMES, 'system', storage),
    modeStore: persisted<Mode>('lh.mode', MODES, 'simple', storage),
  }
}

/** Render inside the theme and mode providers. */
export function renderWith(ui: ReactNode, { mode = 'simple' as Mode } = {}) {
  const s = stores()
  s.modeStore.set(mode)
  const result = render(
    <ThemeProvider store={s.themeStore}>
      <ModeProvider store={s.modeStore}>
        <TooltipProvider>{ui}</TooltipProvider>
      </ModeProvider>
    </ThemeProvider>,
  )
  return { ...result, ...s }
}

/** The main window against the fake app bridge; returns the fake to inspect and drive. */
export function renderApp(opts: FakeOptions = {}, { mode = 'simple' as Mode, hash = '' } = {}) {
  const fake = installFakeTauri(opts)
  window.location.hash = hash
  const s = stores()
  s.modeStore.set(mode)
  const result = render(<App {...s} />)
  return { ...result, ...s, fake }
}

/** Commands the window called, by name. */
export const called = (fake: { calls: [string, unknown][] }, cmd: string) =>
  fake.calls.filter(([c]) => c === cmd).map(([, a]) => a)
