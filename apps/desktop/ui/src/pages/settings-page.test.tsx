// redesign-desktop-shell "Settings page", against the fake app bridge.
import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { called, renderApp } from '@/test-utils'

describe('settings page', () => {
  it('sections of prototypes v1; mode and theme are segmented controls', async () => {
    renderApp({}, { hash: '#/settings' })
    const user = userEvent.setup()
    const sections = await screen.findByRole('navigation', { name: 'Разделы настроек' })
    expect(within(sections).getAllByRole('button').map((b) => b.textContent)).toEqual(['Общие', 'Модули', 'Цели и напоминания', 'Модели', 'Ключи и Telegram', 'Служба и обновления', 'Голос', 'Память и бэкап', 'MCP'])
    expect(screen.getByRole('heading', { level: 1, name: /^Настройки:\s*Общие$/ })).toBeInTheDocument()
    const theme = screen.getByRole('group', { name: 'Тема' })
    await user.click(within(theme).getByRole('button', { name: 'Тёмная' }))
    expect(within(theme).getByRole('button', { name: 'Тёмная' })).toHaveAttribute('aria-pressed', 'true')
    expect(document.documentElement).toHaveAttribute('data-theme', 'dark')
  })

  it('the section menu marks the open section, not always «Общие»', async () => {
    renderApp({}, { hash: '#/settings' })
    const user = userEvent.setup()
    const sections = await screen.findByRole('navigation', { name: 'Разделы настроек' })
    const current = () => within(sections).getAllByRole('button').filter((b) => b.getAttribute('aria-current') === 'page').map((b) => b.textContent)
    expect(current()).toEqual(['Общие'])
    await user.click(within(sections).getByRole('button', { name: 'Голос' }))
    expect(screen.getByRole('heading', { level: 1, name: /^Настройки:\s*Голос$/ })).toBeInTheDocument()
    expect(current()).toEqual(['Голос'])
    await user.click(within(sections).getByRole('button', { name: 'Модели' }))
    expect(current()).toEqual(['Модели'])
  })

  it('a section opened by address is marked in the menu', async () => {
    renderApp({}, { hash: '#/settings/keys' })
    const sections = await screen.findByRole('navigation', { name: 'Разделы настроек' })
    await waitFor(() => expect(within(sections).getByRole('button', { name: 'Ключи и Telegram' })).toHaveAttribute('aria-current', 'page'))
    expect(within(sections).getByRole('button', { name: 'Общие' })).not.toHaveAttribute('aria-current')
  })

  it('the section follows the address: a section click, the same deep link again, Back', async () => {
    renderApp({}, { hash: '#/settings/keys' })
    const user = userEvent.setup()
    const sections = await screen.findByRole('navigation', { name: 'Разделы настроек' })
    const current = () => within(sections).getAllByRole('button').filter((b) => b.getAttribute('aria-current') === 'page').map((b) => b.textContent)
    await user.click(within(sections).getByRole('button', { name: 'Голос' }))
    await waitFor(() => expect(window.location.hash).toBe('#/settings/voice'))
    expect(current()).toEqual(['Голос'])
    // ⌘K «Ключи и Telegram» while another section is open opens it again
    window.location.hash = '#/settings/keys'
    await waitFor(() => expect(current()).toEqual(['Ключи и Telegram']))
    expect(screen.getByRole('heading', { level: 1, name: /^Настройки:\s*Ключи и Telegram$/ })).toBeInTheDocument()
  })

  it('toggle the productivity module', async () => {
    const { fake } = renderApp({}, { hash: '#/settings' })
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Модули' }))
    expect(screen.getByRole('heading', { level: 1, name: /^Настройки:\s*Модули$/ })).toBeInTheDocument()
    const module = await screen.findByTestId('module-productivity')
    const sw = within(module).getByRole('switch', { name: 'Продуктивность и цели' })
    expect(sw).not.toBeChecked()
    const goals = within(module).getByRole('switch', { name: 'Продуктивность и цели: Цели' })
    expect(goals).toBeDisabled()
    await user.click(sw)
    await waitFor(() => expect(sw).toBeChecked())
    expect(called(fake, 'set_module')[0]).toEqual({ id: 'productivity', part: null, enabled: true })
    expect((fake.settings.values.modules as { productivity: { enabled: boolean } }).productivity.enabled).toBe(true)
    // its screens appear in the sidebar
    const nav = screen.getByRole('navigation', { name: 'Little Helper' })
    expect(await within(nav).findByRole('link', { name: 'Входящие' })).toBeInTheDocument()
    // a part can be switched off while the module is on
    await waitFor(() => expect(goals).toBeEnabled())
    await user.click(goals)
    await waitFor(() => expect(goals).not.toBeChecked())
    expect(called(fake, 'set_module')[1]).toEqual({ id: 'productivity', part: 'goals', enabled: false })
  })

  it('default model, providers and shortcut', async () => {
    const { fake } = renderApp({}, { hash: '#/settings' })
    const user = userEvent.setup()
    expect(await screen.findByText('Alt+Shift+Space: работает')).toBeInTheDocument()
    const input = screen.getByRole('textbox', { name: 'Быстрый вопрос: сочетание клавиш' })
    await user.clear(input)
    await user.type(input, 'CmdOrCtrl+Shift+K{Enter}')
    expect(await screen.findByText('CmdOrCtrl+Shift+K: работает')).toBeInTheDocument()
    expect(called(fake, 'set_shortcut')[0]).toEqual({ shortcut: 'CmdOrCtrl+Shift+K' })
    await user.click(screen.getByRole('button', { name: 'Модели' }))
    const select = await screen.findByRole('combobox', { name: 'Модель по умолчанию' })
    await waitFor(() => expect(select).toHaveDisplayValue('fake/echo'))
    await user.selectOptions(select, 'fake/smart')
    await waitFor(() => expect(fake.settings.default_model).toBe('fake/smart'))
    expect(screen.getByRole('list', { name: 'Провайдеры' })).toHaveTextContent('openai: нет ключа')
  })

  it('a shortcut that cannot be registered is reported, not fatal', async () => {
    renderApp({}, { hash: '#/settings' })
    const user = userEvent.setup()
    const input = await screen.findByRole('textbox', { name: 'Быстрый вопрос: сочетание клавиш' })
    await screen.findByText('Alt+Shift+Space: работает')
    await user.clear(input)
    await user.type(input, 'Q{Enter}')
    expect(await screen.findByText(/Сочетание не зарегистрировано: cannot register Q/)).toBeInTheDocument()
  })
})
