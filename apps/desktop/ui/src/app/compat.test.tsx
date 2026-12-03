// Spec: desktop-app "Outdated service" (add-api-compat-check).
import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { commandError } from '@/lib/chat/format'
import { isOutdated, missingFor } from '@/lib/compat'
import { renderApp } from '@/test-utils'

describe('Outdated service', () => {
  it('a current service shows no banner', async () => {
    renderApp()
    await screen.findByRole('combobox', { name: 'Сообщение' })
    expect(screen.queryByTestId('outdated-banner')).toBeNull()
  })

  it('Update from the banner: explanation before the Keychain dialog, steps, result', async () => {
    const user = userEvent.setup()
    const { fake } = renderApp({ missing: ['workspaces', 'goals'] })
    const banner = await screen.findByTestId('outdated-banner')
    expect(banner).toHaveTextContent('Доступно обновление службы')
    expect(banner).not.toHaveTextContent('lh service update')
    expect(screen.getAllByTestId('outdated-banner')).toHaveLength(1)
    await user.click(within(banner).getByRole('button', { name: 'Обновить службу' }))
    const dialog = await screen.findByRole('dialog', { name: 'Перед обновлением' })
    expect(dialog).toHaveTextContent('Разрешать всегда')
    expect(dialog).toHaveTextContent('Apple Developer ID')
    // nothing is updated before «Продолжить»
    expect(fake.calls.some(([c]) => c === 'update_service')).toBe(false)
    await user.click(within(dialog).getByRole('button', { name: 'Продолжить' }))
    expect(await screen.findByRole('dialog', { name: /Служба обновлена до 0\.3\.0/ })).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Готово' }))
    await waitFor(() => expect(screen.queryByTestId('outdated-banner')).toBeNull())
  })

  it('Outdated service banner: a screen needing a missing feature shows the update button instead of a raw error', async () => {
    renderApp({ missing: ['workspaces'] }, { hash: '#/projects' })
    const notice = await screen.findByTestId('outdated-notice')
    expect(notice).toHaveTextContent('Этот экран появился в новой версии службы')
    expect(within(notice).getByRole('button', { name: 'Обновить службу' })).toBeInTheDocument()
    expect(notice).not.toHaveTextContent('Терминал')
    expect(screen.getByRole('heading', { level: 1, name: 'Проекты' })).toBeInTheDocument()
    expect(screen.queryByText(/unknown route|not_found/)).toBeNull()
    // the menu item carries the «needs update» dot
    expect(screen.getAllByRole('img', { name: 'Нужно обновление службы' }).length).toBeGreaterThan(0)
  })

  it('screens the service serves still work', async () => {
    renderApp({ missing: ['workspaces'] }, { hash: '#/memory' })
    expect(await screen.findByRole('heading', { level: 1, name: 'Память' })).toBeInTheDocument()
    expect(screen.queryByTestId('outdated-notice')).toBeNull()
  })

  it('maps the daemon unknown route to the hint', () => {
    const outdated = 'Служба помощника старее приложения — этой функции в ней ещё нет. Обновите службу.'
    expect(commandError({ code: 'not_found', message: 'unknown route' })).toBe(outdated)
    expect(commandError({ code: 'service_outdated', message: 'x' })).toBe(outdated)
    expect(commandError({ code: 'not_found', message: 'no such goal' })).toBe('Не нашёл: возможно, это удалили или переименовали. Обновите список и выберите заново.')
    expect(isOutdated({ code: 'not_found', message: 'no such goal' })).toBe(false)
    expect(missingFor('projects', ['workspaces'])).toBe('workspaces')
    expect(missingFor('chat', ['workspaces'])).toBeNull()
  })
})
