// Spec: redesign-desktop-shell (shell, navigation, legacy link); design-system (palette).
import { act, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { openUrl } from '@/lib/nav'
import { renderApp } from '@/test-utils'
import { parseRoute } from './route'

vi.mock('@/lib/nav', () => ({ openUrl: vi.fn() }))

afterEach(() => {
  vi.mocked(openUrl).mockClear()
})

const ready = () => screen.findByRole('combobox', { name: 'Сообщение' })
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
    expect(await screen.findByRole('heading', { level: 1, name: /^Настройки/ })).toBeInTheDocument()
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
    expect(await screen.findByRole('heading', { level: 1, name: /^Настройки/ })).toBeInTheDocument()
  })

  it('legacy interface reachable from ⌘K only', async () => {
    renderApp()
    await ready()
    // prototypes v1: the sidebar has no legacy or developer entries
    expect(within(nav()).queryByRole('link', { name: 'Старый интерфейс' })).toBeNull()
    const { user } = await palette('старый')
    await user.click(screen.getByRole('option', { name: /^Старый интерфейс/ }))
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
    const { dialog } = await palette('gfvznm')
    expect(within(dialog).getAllByRole('option')[0]).toHaveTextContent('Память')
  })

  it('components page by its route (⌘K), not in the sidebar', async () => {
    renderApp()
    await ready()
    await act(async () => {
      window.location.hash = '#/components'
      window.dispatchEvent(new HashChangeEvent('hashchange'))
    })
    expect(await screen.findByRole('heading', { level: 1, name: 'Компоненты' })).toBeInTheDocument()
    expect(within(nav()).queryByRole('link', { name: 'Компоненты' })).toBeNull()
  })

  it('nav_v2_extended: six items, «Система» in Extended, settings last', async () => {
    renderApp({ productivity: true, uiMode: 'extended' })
    await ready()
    // Чат/Память/Настройки render at once; the module screens and «Система» (ui.mode) come
    // with get_settings, which has no fixed order with the composer: wait for them first.
    await within(nav()).findByRole('link', { name: 'Цели' })
    await within(nav()).findByRole('link', { name: 'Система' })
    const links = within(nav()).getAllByRole('link')
    expect(links.map((l) => l.textContent)).toEqual(['Сегодня', 'Входящие', 'Чат', 'Проекты', 'Цели', 'Память', 'Система', 'Настройки'])
  })

  it('nav_v2_simple: no «Система»; the old screens stay reachable by route and ⌘K', async () => {
    renderApp({ productivity: true })
    await ready()
    await within(nav()).findByRole('link', { name: 'Цели' })
    expect(within(nav()).queryByRole('link', { name: 'Система' })).toBeNull()
    expect(within(nav()).getAllByRole('link').map((l) => l.textContent)).toEqual(['Сегодня', 'Входящие', 'Чат', 'Проекты', 'Цели', 'Память', 'Настройки'])
    window.location.hash = '#/permissions'
    expect(await screen.findByRole('navigation', { name: 'Система' })).toBeInTheDocument()
    expect(within(nav()).getByRole('link', { name: 'Память' })).not.toHaveAttribute('aria-current')
    window.location.hash = '#/people'
    await waitFor(() => expect(within(nav()).getByRole('link', { name: 'Память' })).toHaveAttribute('aria-current', 'page'))
    const { dialog } = await palette('журнал работы')
    expect(within(dialog).getByRole('option', { name: /Журнал работы/ })).toBeInTheDocument()
  })

  it('without the productivity module its screens are not in the sidebar or ⌘K', async () => {
    renderApp()
    await ready()
    expect(within(nav()).queryByRole('link', { name: 'Сегодня' })).toBeNull()
    const { dialog } = await palette('сегодня')
    expect(within(dialog).queryByRole('option', { name: /^Сегодня/ })).toBeNull()
  })

  it('title bar: a thread waiting for a decision is announced and opens', async () => {
    renderApp({
      threads: [
        {
          id: 'th-w',
          title: 'Ждёт',
          events: [
            { type: 'user_message', text: 'Запиши файл' },
            { type: 'turn_started', turn_id: 't', model: 'fake/echo' },
            { type: 'tool_call', turn_id: 't', call_id: 'c', tool: 'fs_write', args: { path: 'a.md' } },
            { type: 'approval_requested', turn_id: 't', call_id: 'c', tool: 'fs_write', args: { path: 'a.md' }, risk: 'write' },
          ],
        },
      ],
    })
    await ready()
    const user = userEvent.setup()
    const pill = await screen.findByRole('button', { name: 'Нужно решение · 1' })
    expect(within(nav()).getByRole('link', { name: /Чат/ })).toHaveTextContent('1')
    expect(screen.getByText('Облачные модели: можно')).toBeInTheDocument()
    await user.click(pill)
    expect(await screen.findByTestId('approval')).toHaveAttribute('data-status', 'pending')
  })

  it('⌘\\ hides and shows the sidebar', async () => {
    renderApp()
    await ready()
    const user = userEvent.setup()
    const toggle = screen.getByRole('button', { name: /Скрыть боковую панель/ })
    expect(toggle).toHaveAttribute('aria-pressed', 'true')
    await user.keyboard('{Meta>}\\{/Meta}')
    expect(screen.getByRole('button', { name: /Показать боковую панель/ })).toHaveAttribute('aria-pressed', 'false')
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
