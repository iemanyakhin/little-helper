// Spec: design-system — Simple and Extended modes.
import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { ApprovalCard } from '@/components/lh/approval-card'
import type { Approval } from '@/lib/types'
import { memoryStorage, renderWith, stores } from '@/test-utils'
import { App } from './App'
import { installFakeTauri } from '@/testing/fake-tauri'
import { Extended } from './mode'

const approval: Approval = {
  id: 'a1',
  title: 'Изменить файл notes/plan.md',
  skill: 'Файлы',
  dest: 'на устройстве',
  reversible: true,
  args: '{"path":"notes/plan.md"}',
  rule: 'fs_write: всегда спрашивать',
  status: 'pending',
}

describe('modes', () => {
  it('simple by default', () => {
    const s = stores()
    expect(s.modeStore.get()).toBe('simple')
    renderWith(<Extended>расширенное</Extended>)
    expect(screen.queryByText('расширенное')).toBeNull()
  })

  it('switch from the palette', async () => {
    const user = userEvent.setup()
    const storage = memoryStorage()
    const s = stores(storage)
    installFakeTauri()
    render(<App {...s} />)
    await screen.findByRole('combobox', { name: 'Сообщение' })
    expect(screen.queryByTestId('status-bar')).toBeNull()
    await user.keyboard('{Meta>}k{/Meta}')
    const dialog = await screen.findByRole('dialog')
    await user.type(within(dialog).getByRole('combobox'), 'Расширенный')
    await user.click(within(dialog).getByRole('option', { name: /Расширенный режим/ }))
    expect(s.modeStore.get()).toBe('extended')
    expect(await screen.findByTestId('status-bar')).toBeInTheDocument()
    // still Extended after a "reload"
    expect(stores(storage).modeStore.get()).toBe('extended')
  })

  it('approval in both modes', () => {
    for (const mode of ['simple', 'extended'] as const) {
      const { unmount } = renderWith(<ApprovalCard approval={approval} onDecide={() => {}} />, { mode })
      for (const name of ['Разрешить', 'Отклонить', 'Разрешать в этом разговоре'])
        expect(screen.getByRole('button', { name })).toBeInTheDocument()
      if (mode === 'extended') expect(screen.getByTestId('approval-extended')).toHaveTextContent('notes/plan.md')
      else expect(screen.queryByTestId('approval-extended')).toBeNull()
      unmount()
    }
  })
})
