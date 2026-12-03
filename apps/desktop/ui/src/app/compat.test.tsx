// Spec: desktop-app "Outdated service" (add-api-compat-check).
import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { commandError } from '@/lib/chat/format'
import { isOutdated, missingFor } from '@/lib/compat'
import { renderApp } from '@/test-utils'

const HINT = 'Служба устарела: обновите её — lh service update'

describe('Outdated service', () => {
  it('a current service shows no banner', async () => {
    renderApp()
    await screen.findByRole('combobox', { name: 'Сообщение' })
    expect(screen.queryByTestId('outdated-banner')).toBeNull()
  })

  it('Outdated service banner: one banner with a copy button', async () => {
    const user = userEvent.setup() // installs its own clipboard: replace it after
    const writeText = vi.fn().mockResolvedValue(undefined)
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true })
    renderApp({ missing: ['workspaces', 'goals'] })
    const banner = await screen.findByTestId('outdated-banner')
    expect(banner).toHaveTextContent(HINT)
    expect(screen.getAllByTestId('outdated-banner')).toHaveLength(1)
    await user.click(within(banner).getByRole('button', { name: /Копировать команду/ }))
    expect(writeText).toHaveBeenCalledWith('lh service update')
    expect(await screen.findByText('Скопировано')).toBeInTheDocument()
  })

  it('Outdated service banner: a screen needing a missing feature shows the hint instead of a raw error', async () => {
    renderApp({ missing: ['workspaces'] }, { hash: '#/projects' })
    const notice = await screen.findByTestId('outdated-notice')
    expect(notice).toHaveTextContent('Служба устарела')
    expect(notice).toHaveTextContent('lh service update')
    expect(screen.getByRole('heading', { level: 1, name: 'Проекты' })).toBeInTheDocument()
    expect(screen.queryByText(/unknown route|not_found/)).toBeNull()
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
