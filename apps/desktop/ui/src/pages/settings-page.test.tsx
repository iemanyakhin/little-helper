// redesign-desktop-shell "Settings page", against the fake app bridge.
import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { called, renderApp } from '@/test-utils'

describe('settings page', () => {
  it('toggle the productivity module', async () => {
    const { fake } = renderApp({}, { hash: '#/settings' })
    const user = userEvent.setup()
    const module = await screen.findByTestId('module-productivity')
    const sw = within(module).getByRole('switch', { name: 'Продуктивность и цели' })
    expect(sw).not.toBeChecked()
    const goals = within(module).getByRole('switch', { name: 'Продуктивность и цели: Цели' })
    expect(goals).toBeDisabled()
    await user.click(sw)
    await waitFor(() => expect(sw).toBeChecked())
    expect(called(fake, 'set_module')[0]).toEqual({ id: 'productivity', part: null, enabled: true })
    expect((fake.settings.values.modules as { productivity: { enabled: boolean } }).productivity.enabled).toBe(true)
    // a part can be switched off while the module is on
    await waitFor(() => expect(goals).toBeEnabled())
    await user.click(goals)
    await waitFor(() => expect(goals).not.toBeChecked())
    expect(called(fake, 'set_module')[1]).toEqual({ id: 'productivity', part: 'goals', enabled: false })
  })

  it('default model, providers and shortcut', async () => {
    const { fake } = renderApp({}, { hash: '#/settings' })
    const user = userEvent.setup()
    const select = await screen.findByRole('combobox', { name: 'Модель по умолчанию' })
    await waitFor(() => expect(select).toHaveDisplayValue('fake/echo'))
    await user.selectOptions(select, 'fake/smart')
    await waitFor(() => expect(fake.settings.default_model).toBe('fake/smart'))
    expect(screen.getByRole('list', { name: 'Провайдеры' })).toHaveTextContent('openai: нет ключа')
    expect(await screen.findByText('Alt+Shift+Space: работает')).toBeInTheDocument()
    const input = screen.getByRole('textbox', { name: 'Быстрый вопрос: сочетание клавиш' })
    await user.clear(input)
    await user.type(input, 'CmdOrCtrl+Shift+K{Enter}')
    expect(await screen.findByText('CmdOrCtrl+Shift+K: работает')).toBeInTheDocument()
    expect(called(fake, 'set_shortcut')[0]).toEqual({ shortcut: 'CmdOrCtrl+Shift+K' })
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
