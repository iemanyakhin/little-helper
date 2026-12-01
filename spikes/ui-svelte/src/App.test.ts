import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import App from './App.svelte'

describe('chat screen', () => {
  it('streams a reply with tool lines and resolves the approval card', async () => {
    const user = userEvent.setup()
    render(App, { tokenMs: 0 })
    await user.type(screen.getByRole('textbox'), 'Обнови заметку с планом{Enter}')
    const card = await screen.findByTestId('approval', {}, { timeout: 5000 })
    expect(screen.getAllByTestId('tool-line')).toHaveLength(2)
    expect(card).toHaveTextContent('Изменить файл notes/plan.md')
    await user.click(screen.getByRole('button', { name: 'Разрешить' }))
    expect(await screen.findByTestId('approval-done')).toHaveTextContent('✓ Разрешено')
    expect(await screen.findByText(/Готово: план обновлён/)).toBeInTheDocument()
  })

  it('opens ⌘K and finds «Сегодня» typed in the English layout', async () => {
    const user = userEvent.setup()
    render(App, { tokenMs: 0 })
    await user.keyboard('{Meta>}k{/Meta}')
    await user.type(await screen.findByPlaceholderText('Введите команду…'), 'ctujlyz')
    const options = screen.getAllByRole('option')
    expect(options[0]).toHaveTextContent('Сегодня')
    await user.keyboard('{Enter}')
    expect(screen.getByTestId('status')).toHaveTextContent('Выполнено: Сегодня')
  })
})
