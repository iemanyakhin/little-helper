// desktop-speech scenarios (change add-tts) against the fake app bridge, whose speaker never
// makes a sound: «Озвучить» with pause/resume/stop and progress, `/say`, stop on a new
// message, the voice settings, no voice.
import { act, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it } from 'vitest'
import { resetSpeech } from '@/lib/speech'
import { called, renderApp } from '@/test-utils'

afterEach(() => resetSpeech())

const THREAD = {
  id: 'th',
  title: 'План',
  events: [
    { type: 'user_message', text: 'Какой план?' },
    { type: 'turn_started', turn_id: 't1', model: 'fake/echo' },
    { type: 'assistant_message', turn_id: 't1', text: 'Утром спорт.\n\n```\nls\n```\n\nВ 15:00 созвон.', partial: false },
    { type: 'turn_finished', turn_id: 't1', stop_reason: 'end_turn', usage: {} },
  ],
}

const composer = () => screen.findByRole('combobox', { name: 'Сообщение' })

describe('reading aloud', () => {
  it('speak button with pause, resume, stop and progress', async () => {
    const { fake } = renderApp({ threads: [THREAD], speech: { paragraphMs: 60_000 } }, { hash: '#/chat/th' })
    const user = userEvent.setup()
    const answer = await screen.findByTestId('msg-assistant')
    await user.click(within(answer).getByRole('button', { name: 'Озвучить' }))
    expect(fake.spoken).toHaveLength(1)
    expect(fake.spoken[0].text).toContain('В 15:00 созвон.')
    expect(fake.spoken[0].source).toBe('msg:th:3')
    const controls = await within(answer).findByRole('group', { name: 'Озвучивание' })
    expect(within(controls).getByRole('progressbar', { name: 'Прогресс озвучивания' })).toHaveAttribute('aria-valuetext', 'абзац 1 из 2')
    await user.click(within(controls).getByRole('button', { name: 'Пауза' }))
    expect(fake.speech.state).toBe('paused')
    await user.click(await within(controls).findByRole('button', { name: 'Продолжить' }))
    expect(fake.speech.state).toBe('playing')
    await user.click(within(controls).getByRole('button', { name: 'Остановить озвучивание' }))
    expect(fake.speech.state).toBe('idle')
    expect(await within(answer).findByRole('button', { name: 'Озвучить' })).toBeInTheDocument()
    expect(called(fake, 'speech_control').map((a) => (a as { action: string }).action)).toEqual(['pause', 'resume', 'stop'])
  })

  it('reading ends by itself', async () => {
    const { fake } = renderApp({ threads: [THREAD], speech: { paragraphMs: 200 } }, { hash: '#/chat/th' })
    const answer = await screen.findByTestId('msg-assistant')
    await userEvent.setup().click(within(answer).getByRole('button', { name: 'Озвучить' }))
    await within(answer).findByRole('progressbar')
    await waitFor(() => expect(within(answer).getByRole('button', { name: 'Озвучить' })).toBeInTheDocument(), { timeout: 3000 })
    expect(fake.speech.progress).toBe(1)
  })

  it('a new message stops reading', async () => {
    const { fake } = renderApp({ threads: [THREAD], speech: { paragraphMs: 60_000 } }, { hash: '#/chat/th' })
    const user = userEvent.setup()
    const answer = await screen.findByTestId('msg-assistant')
    await user.click(within(answer).getByRole('button', { name: 'Озвучить' }))
    await within(answer).findByRole('progressbar')
    await user.type(await composer(), 'Спасибо{Enter}')
    await waitFor(() => expect(fake.speech.state).toBe('idle'))
    await waitFor(() => expect(within(screen.getAllByTestId('msg-assistant')[0]).getByRole('button', { name: 'Озвучить' })).toBeInTheDocument())
  })

  it('/say reads text or the last answer without the model', async () => {
    const { fake } = renderApp({ threads: [THREAD], speech: { paragraphMs: 60_000 } }, { hash: '#/chat/th' })
    const user = userEvent.setup()
    const input = await composer()
    await user.type(input, '/say Привет, мир{Enter}')
    await waitFor(() => expect(fake.spoken).toHaveLength(1))
    expect(fake.spoken[0]).toMatchObject({ text: 'Привет, мир', source: 'say' })
    // a reading no answer owns: the bar above the composer
    const bar = await screen.findByTestId('speech-bar')
    expect(within(bar).getByRole('button', { name: 'Пауза' })).toBeInTheDocument()
    // Enter picks `/say` from the menu, the second sends it
    await user.type(input, '/say{Enter}{Enter}')
    await waitFor(() => expect(fake.spoken).toHaveLength(2))
    expect(fake.spoken[1].source).toBe('msg:th:3')
    expect(called(fake, 'send_message')).toHaveLength(0)
    await waitFor(() => expect(screen.queryByTestId('speech-bar')).not.toBeInTheDocument())
    expect(within(screen.getByTestId('msg-assistant')).getByRole('group', { name: 'Озвучивание' })).toBeInTheDocument()
  })

  it('no voice shows the reason', async () => {
    const { fake } = renderApp(
      { threads: [THREAD], speech: { unavailable: 'нет голоса: установите espeak-ng' } },
      { hash: '#/chat/th' },
    )
    const answer = await screen.findByTestId('msg-assistant')
    await userEvent.setup().click(within(answer).getByRole('button', { name: 'Озвучить' }))
    expect(await screen.findByText(/На этом компьютере нет голоса для озвучивания/)).toBeInTheDocument()
    expect(fake.spoken).toHaveLength(0)
  })
})

describe('voice settings', () => {
  it('voices, rate and a sample', async () => {
    const { fake } = renderApp({ speech: { paragraphMs: 60_000 } }, { hash: '#/settings' })
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Голос' }))
    const ru = await screen.findByRole('combobox', { name: 'Голос для русского' })
    await waitFor(() => expect(ru).toBeEnabled())
    expect(within(ru).getAllByRole('option').map((o) => o.textContent)).toEqual(['Автоматически: Yuri (Enhanced)', 'Milena', 'Yuri (Enhanced)'])
    const en = screen.getByRole('combobox', { name: 'Голос для английского' })
    expect(within(en).getAllByRole('option').map((o) => o.textContent)).toEqual(['Системный по умолчанию', 'Daniel'])
    await user.selectOptions(ru, 'Yuri (Enhanced)')
    await waitFor(() => expect((fake.settings.values.speech as { voice: string }).voice).toBe('Yuri (Enhanced)'))
    const rate = screen.getByRole('spinbutton', { name: 'Скорость' })
    await user.clear(rate)
    await user.type(rate, '220{Enter}')
    await waitFor(() => expect((fake.settings.values.speech as { rate: number }).rate).toBe(220))
    await user.click(screen.getByRole('button', { name: 'Прослушать' }))
    expect(fake.spoken.at(-1)?.source).toBe('settings')
    await act(async () => {
      await user.selectOptions(ru, '')
    })
    await waitFor(() => expect((fake.settings.values.speech as { voice: string | null }).voice).toBeNull())
  })

  it('no voice on Linux', async () => {
    renderApp({ speech: { unavailable: 'нет голоса: установите espeak-ng' } }, { hash: '#/settings' })
    await userEvent.setup().click(await screen.findByRole('button', { name: 'Голос' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('нет голоса: установите espeak-ng')
    expect(screen.getByRole('button', { name: 'Прослушать' })).toBeDisabled()
  })

  it('natural_voice_download_sample_and_choice (simplify-voice-ux)', async () => {
    const { fake } = renderApp({ speech: { paragraphMs: 60_000 } }, { hash: '#/settings' })
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Голос' }))
    const list = await screen.findByRole('list', { name: 'Естественные голоса' })
    expect(screen.getByText(/вместе с первым голосом — движок, 27 МБ/)).toBeInTheDocument()
    await user.click(within(list).getByRole('button', { name: 'Скачать Ирина — женский, русский' }))
    expect(called(fake, 'speech_voice_download')).toEqual([{ voice: 'piper:ru_RU-irina-medium' }])
    expect(await within(list).findByRole('progressbar', { name: 'Скачивание голоса Ирина' })).toBeInTheDocument()
    // ready: it reads by default, the sample plays with it
    await within(list).findByRole('button', { name: 'Прослушать голос Ирина' }, { timeout: 4000 })
    expect(within(screen.getByTestId('tts-piper:ru_RU-irina-medium')).getByText('Читает сейчас')).toBeInTheDocument()
    const ru = screen.getByRole('combobox', { name: 'Голос для русского' })
    expect(within(ru).getAllByRole('option')[0]).toHaveTextContent('Автоматически: Ирина (Piper)')
    await user.click(within(list).getByRole('button', { name: 'Прослушать голос Ирина' }))
    expect(fake.spoken.at(-1)).toMatchObject({ source: 'settings', voice: 'piper:ru_RU-irina-medium' })
    // choosing a system voice, then the neural one again
    await user.selectOptions(ru, 'Milena')
    await waitFor(() => expect((fake.settings.values.speech as { voice: string }).voice).toBe('Milena'))
    await user.click(within(list).getByRole('button', { name: 'Выбрать голос Ирина' }))
    await waitFor(() => expect((fake.settings.values.speech as { voice: string }).voice).toBe('piper:ru_RU-irina-medium'))
    expect(screen.getByText(/подхватываются автоматически/)).toBeInTheDocument()
  })

  it('auto_send_setting (simplify-voice-ux)', async () => {
    const { fake } = renderApp({}, { hash: '#/settings' })
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Голос' }))
    await user.click(await screen.findByRole('switch', { name: 'Отправлять сразу' }))
    await waitFor(() => expect((fake.settings.values.voice_input as { auto_send: boolean }).auto_send).toBe(true))
  })
})
