// Spec: design-system — Desktop app serves the new UI; Component set (palette).
import { act, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { openUrl } from '@/lib/nav'
import { stores } from '@/test-utils'
import { App } from './App'

vi.mock('@/lib/nav', () => ({ openUrl: vi.fn() }))

afterEach(() => {
  vi.mocked(openUrl).mockClear()
  delete (window as { __TAURI__?: unknown }).__TAURI__
})

describe('shell', () => {
  it('legacy chat reachable', async () => {
    render(<App {...stores()} />)
    const nav = screen.getByRole('navigation', { name: 'Little Helper' })
    expect(within(nav).getByRole('link', { name: 'Чат' })).toHaveAttribute('href', 'legacy/index.html')
    expect(within(nav).getByRole('link', { name: 'Память' })).toHaveAttribute('href', 'legacy/index.html#memory')
    // and from ⌘K
    const user = userEvent.setup()
    await user.keyboard('{Meta>}k{/Meta}')
    await user.type(within(await screen.findByRole('dialog')).getByRole('combobox'), 'чат')
    await user.click(screen.getByRole('option', { name: /^Чат/ }))
    expect(openUrl).toHaveBeenCalledWith('legacy/index.html')
  })

  it('open a thread from quick ask', async () => {
    const handlers = new Map<string, (e: { payload: unknown }) => void>()
    ;(window as { __TAURI__?: unknown }).__TAURI__ = {
      core: { invoke: vi.fn() },
      event: {
        listen: (name: string, cb: (e: { payload: unknown }) => void) => {
          handlers.set(name, cb)
          return Promise.resolve(() => handlers.delete(name))
        },
      },
    }
    render(<App {...stores()} />)
    await act(async () => {})
    act(() => handlers.get('open-thread')!({ payload: 'th 42' }))
    expect(openUrl).toHaveBeenCalledWith('legacy/index.html#thread=th%2042')
    act(() => handlers.get('choose-model')!({ payload: null }))
    expect(openUrl).toHaveBeenCalledWith('legacy/index.html#choose-model')
  })

  it('palette finds a command typed in the wrong layout', async () => {
    const user = userEvent.setup()
    render(<App {...stores()} />)
    await user.click(screen.getByRole('button', { name: /Поиск и команды/ }))
    const dialog = await screen.findByRole('dialog')
    await user.type(within(dialog).getByRole('combobox'), 'ctujlyz')
    const options = within(dialog).getAllByRole('option')
    expect(options[0]).toHaveTextContent('Сегодня')
  })

  it('components page from the sidebar', async () => {
    render(<App {...stores()} />)
    await act(async () => {
      window.location.hash = '#/components'
      window.dispatchEvent(new HashChangeEvent('hashchange'))
    })
    expect(await screen.findByRole('heading', { level: 1, name: 'Компоненты' })).toBeInTheDocument()
    expect(screen.getByRole('link', { name: 'Компоненты' })).toHaveAttribute('aria-current', 'page')
  })
})
