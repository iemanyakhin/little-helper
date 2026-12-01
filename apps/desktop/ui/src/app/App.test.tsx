// Spec: redesign-desktop-shell (shell, navigation, legacy link); design-system (palette).
import { act, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { openUrl } from '@/lib/nav'
import { renderApp } from '@/test-utils'
import { parseRoute } from './route'

vi.mock('@/lib/nav', () => ({ openUrl: vi.fn() }))

afterEach(() => {
  vi.mocked(openUrl).mockClear()
})

const ready = () => screen.findByRole('textbox', { name: 'Сообщение' })
const nav = () => screen.getByRole('navigation', { name: 'Little Helper' })

async function palette(query: string) {
  const user = userEvent.setup()
  await user.keyboard('{Meta>}k{/Meta}')
  const dialog = await screen.findByRole('dialog')
  await user.type(within(dialog).getByRole('combobox'), query)
  return { user, dialog }
}

describe('shell', () => {
  it('sidebar navigation between chat, memory and settings', async () => {
    renderApp()
    await ready()
    const user = userEvent.setup()
    await user.click(within(nav()).getByRole('link', { name: 'Память' }))
    expect(await screen.findByRole('heading', { level: 1, name: 'Память' })).toBeInTheDocument()
    expect(within(nav()).getByRole('link', { name: 'Память' })).toHaveAttribute('aria-current', 'page')
    await user.click(within(nav()).getByRole('link', { name: 'Настройки' }))
    expect(await screen.findByRole('heading', { level: 1, name: 'Настройки' })).toBeInTheDocument()
    await user.click(within(nav()).getByRole('link', { name: 'Чат' }))
    expect(await ready()).toBeVisible()
  })

  it('⌘K opens screens', async () => {
    renderApp()
    await ready()
    const { user } = await palette('память')
    await user.click(screen.getByRole('option', { name: /^Память/ }))
    expect(await screen.findByRole('heading', { level: 1, name: 'Память' })).toBeInTheDocument()
    const p = await palette('настр')
    await p.user.click(screen.getByRole('option', { name: /^Настройки/ }))
    expect(await screen.findByRole('heading', { level: 1, name: 'Настройки' })).toBeInTheDocument()
  })

  it('legacy interface reachable', async () => {
    renderApp()
    await ready()
    expect(within(nav()).getByRole('link', { name: 'Старый интерфейс' })).toHaveAttribute('href', 'legacy/index.html')
    const { user } = await palette('старый')
    await user.click(screen.getByRole('option', { name: /Старый интерфейс/ }))
    expect(openUrl).toHaveBeenCalledWith('legacy/index.html')
  })

  it('the chat keeps following its thread while another page is shown', async () => {
    const { fake } = renderApp({ delay: 20 })
    const user = userEvent.setup()
    await user.type(await ready(), 'Ответь медленно{Enter}')
    await screen.findByRole('button', { name: 'Стоп' })
    await user.click(within(nav()).getByRole('link', { name: 'Память' }))
    await screen.findByRole('heading', { level: 1, name: 'Память' })
    expect(fake.calls.filter(([c]) => c === 'unfollow')).toHaveLength(1) // only before the new thread
    await user.click(within(nav()).getByRole('link', { name: 'Чат' }))
    expect(await within(screen.getByRole('log')).findByText(/длинный/)).toBeInTheDocument()
  })

  it('palette finds a command typed in the wrong layout', async () => {
    renderApp()
    await ready()
    const { dialog } = await palette('ctujlyz')
    expect(within(dialog).getAllByRole('option')[0]).toHaveTextContent('Сегодня')
  })

  it('components page from the sidebar', async () => {
    renderApp()
    await ready()
    await act(async () => {
      window.location.hash = '#/components'
      window.dispatchEvent(new HashChangeEvent('hashchange'))
    })
    expect(await screen.findByRole('heading', { level: 1, name: 'Компоненты' })).toBeInTheDocument()
    expect(screen.getByRole('link', { name: 'Компоненты' })).toHaveAttribute('aria-current', 'page')
  })
})

describe('routes', () => {
  it('parse', () => {
    expect(parseRoute('')).toEqual({ page: 'chat' })
    expect(parseRoute('#/chat/th%201/7')).toEqual({ page: 'chat', threadId: 'th 1', seq: 7 })
    expect(parseRoute('#/chat/th')).toEqual({ page: 'chat', threadId: 'th' })
    expect(parseRoute('#/memory/f1')).toEqual({ page: 'memory', factId: 'f1' })
    expect(parseRoute('#/settings')).toEqual({ page: 'settings' })
    expect(parseRoute('#/nope')).toEqual({ page: 'chat' })
  })
})
