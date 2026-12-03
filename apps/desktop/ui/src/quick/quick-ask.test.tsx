// desktop-app "Quick ask window" and "First-run default model" in the new quick ask window.
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { ModeProvider } from '@/app/mode'
import { ThemeProvider } from '@/app/theme'
import { installFakeTauri, type FakeOptions } from '@/testing/fake-tauri'
import { called, stores } from '@/test-utils'
import { QuickAsk } from './quick-ask'

function renderQuick(opts: FakeOptions = {}) {
  const fake = installFakeTauri(opts)
  const s = stores()
  render(
    <ThemeProvider store={s.themeStore}>
      <ModeProvider store={s.modeStore}>
        <QuickAsk />
      </ModeProvider>
    </ThemeProvider>,
  )
  return fake
}

describe('quick ask window', () => {
  it('quick question', async () => {
    const fake = renderQuick()
    const user = userEvent.setup()
    await user.type(screen.getByRole('textbox', { name: 'Быстрый вопрос' }), 'Сколько будет 2+2?{Enter}')
    // the answer streams in the small window
    await waitFor(() => expect(screen.getByTestId('quick-answer')).toHaveTextContent('Ответ: Сколько будет 2+2?'))
    // and the thread exists for the main window list
    expect([...fake.threads.values()].map((t) => t.title)).toEqual(['Сколько будет 2+2?'])
    expect(called(fake, 'send_message')[0]).toMatchObject({ model: null })
    // a link opens the thread in the main window
    await user.click(screen.getByRole('button', { name: 'Открыть в главном окне' }))
    expect(called(fake, 'open_in_main')[0]).toEqual({ threadId: [...fake.threads.keys()][0] })
  })

  it('quick ask without default model', async () => {
    const fake = renderQuick({ defaultModel: null })
    const user = userEvent.setup()
    await user.type(screen.getByRole('textbox', { name: 'Быстрый вопрос' }), 'Привет{Enter}')
    expect(await screen.findByTestId('quick-status')).toHaveTextContent('Выберите модель по умолчанию')
    // no request is sent
    expect(called(fake, 'create_thread')).toHaveLength(0)
    expect(called(fake, 'send_message')).toHaveLength(0)
    await user.click(screen.getByRole('button', { name: 'Выбрать модель' }))
    expect(called(fake, 'choose_model')).toHaveLength(1)
  })

  it('Esc hides the window; a pending approval is named', async () => {
    const fake = renderQuick()
    const user = userEvent.setup()
    const input = screen.getByRole('textbox', { name: 'Быстрый вопрос' })
    await user.type(input, 'Запиши файл{Enter}')
    expect(await screen.findByText('Нужно ваше разрешение: Записать файл')).toBeInTheDocument()
    await user.type(input, '{Escape}')
    expect(called(fake, 'hide_quick')).toHaveLength(1)
  })
})
