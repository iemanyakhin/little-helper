// Spec: design-system — Theming.
import { act, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { memoryStorage, renderWith, stores } from '@/test-utils'
import initScript from '../../public/theme-init.js?raw'
import { applyTheme, useTheme } from './theme'

function Probe() {
  const [theme, setTheme] = useTheme()
  return (
    <button type="button" onClick={() => setTheme('dark')}>
      {theme}
    </button>
  )
}

describe('theming', () => {
  it('follows the OS', () => {
    renderWith(<Probe />)
    expect(screen.getByRole('button')).toHaveTextContent('system')
    expect(document.documentElement.dataset.theme).toBeUndefined()
  })

  it('manual theme kept', () => {
    const storage = memoryStorage()
    const first = stores(storage)
    act(() => first.themeStore.set('dark'))
    expect(storage.data.get('lh.theme')).toBe('dark')
    // "reload": a new store over the same storage
    const second = stores(storage)
    expect(second.themeStore.get()).toBe('dark')
    applyTheme(second.themeStore.get())
    expect(document.documentElement.dataset.theme).toBe('dark')
    // back to system removes the attribute and the saved value
    second.themeStore.set('system')
    applyTheme(second.themeStore.get())
    expect(document.documentElement.dataset.theme).toBeUndefined()
    expect(storage.data.has('lh.theme')).toBe(false)
  })

  it('provider applies the choice to <html>', async () => {
    renderWith(<Probe />)
    await act(async () => screen.getByRole('button').click())
    expect(document.documentElement.dataset.theme).toBe('dark')
  })

  it('theme-init.js applies the saved theme before the first paint', () => {
    const code = initScript
    window.localStorage.setItem('lh.theme', 'light')
    new Function(code)()
    expect(document.documentElement.dataset.theme).toBe('light')
    delete document.documentElement.dataset.theme
    window.localStorage.setItem('lh.theme', 'bogus')
    new Function(code)()
    expect(document.documentElement.dataset.theme).toBeUndefined()
  })
})
