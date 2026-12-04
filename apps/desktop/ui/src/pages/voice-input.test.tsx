// Voice input in the app (change add-voice-input) against the fake app bridge and the fake
// microphone (`window.__LH_FAKE_RECORDER__`). Test names follow the scenarios.
import { fireEvent, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { HOLD_MS } from '@/components/lh/voice-input'
import { called, renderApp } from '@/test-utils'

const SAID = 'Позвонить Ивану послезавтра в 10'

describe('voice input (add-voice-input)', () => {
  it('dictate_into_the_composer: the text goes into the field, the user sends it', async () => {
    const { fake } = renderApp()
    const user = userEvent.setup()
    const box = await screen.findByRole('combobox', { name: 'Сообщение' })
    await user.type(box, 'Напомни:')
    await user.click(screen.getByRole('button', { name: 'Голосовой ввод' }))
    const panel = await screen.findByRole('group', { name: 'Идёт запись' })
    const meter = within(panel).getByRole('meter', { name: 'Громкость' })
    await waitFor(() => expect(Number(meter.getAttribute('aria-valuenow'))).toBeGreaterThan(0))
    await user.click(screen.getByRole('button', { name: 'Готово: распознать' }))
    await waitFor(() => expect(box).toHaveValue(`Напомни: ${SAID}`))
    expect(called(fake, 'stt_transcribe')).toEqual([{ audio: 'UklGRgAAAAA=', mime: 'audio/wav', language: null, workspaceId: null }])
    expect(called(fake, 'send_message')).toHaveLength(0)
    expect(screen.queryByRole('group', { name: 'Идёт запись' })).toBeNull()
  })

  it('cancel_a_recording: «Отменить» drops the audio', async () => {
    const { fake } = renderApp()
    const user = userEvent.setup()
    const box = await screen.findByRole('combobox', { name: 'Сообщение' })
    await user.click(screen.getByRole('button', { name: 'Голосовой ввод' }))
    const panel = await screen.findByRole('group', { name: 'Идёт запись' })
    await user.click(within(panel).getByRole('button', { name: 'Отменить' }))
    await waitFor(() => expect(fake.recorder.cancelled).toBe(1))
    expect(called(fake, 'stt_transcribe')).toHaveLength(0)
    expect(box).toHaveValue('')
  })

  it('push_to_talk: hold ⌥Space in the field, release to recognize', async () => {
    const { fake } = renderApp()
    const box = await screen.findByRole('combobox', { name: 'Сообщение' })
    box.focus()
    fireEvent.keyDown(box, { key: ' ', code: 'Space', altKey: true })
    fireEvent.keyDown(box, { key: ' ', code: 'Space', altKey: true, repeat: true })
    await screen.findByRole('group', { name: 'Идёт запись' })
    expect(fake.recorder.started).toBe(1)
    await new Promise((r) => setTimeout(r, HOLD_MS + 50)) // held, not tapped
    fireEvent.keyUp(box, { key: ' ', code: 'Space', altKey: true })
    await waitFor(() => expect(box).toHaveValue(SAID))
    expect(fake.recorder.stopped).toBe(1)
  })

  it('escape_cancels_push_to_talk', async () => {
    const { fake } = renderApp()
    const box = await screen.findByRole('combobox', { name: 'Сообщение' })
    fireEvent.keyDown(box, { key: ' ', code: 'Space', altKey: true })
    await screen.findByRole('group', { name: 'Идёт запись' })
    fireEvent.keyDown(box, { key: 'Escape', code: 'Escape' })
    await waitFor(() => expect(fake.recorder.cancelled).toBe(1))
    fireEvent.keyUp(box, { key: ' ', code: 'Space' })
    expect(called(fake, 'stt_transcribe')).toHaveLength(0)
  })

  it('first_recording_offers_the_model_inline_and_explains_the_prompt_once', async () => {
    const { fake } = renderApp({ stt: { model: 'missing' }, micExplained: false })
    const user = userEvent.setup()
    await screen.findByRole('combobox', { name: 'Сообщение' })
    await user.click(screen.getByRole('button', { name: 'Голосовой ввод' }))
    // no dialog for the model: an offer right at the microphone
    const offer = await screen.findByRole('group', { name: 'Нужна модель распознавания речи' })
    expect(screen.queryByRole('dialog')).toBeNull()
    await user.click(within(offer).getByRole('button', { name: 'Скачать модель (488 МБ)' }))
    expect(await within(offer).findByRole('progressbar', { name: 'Скачивание модели' })).toBeInTheDocument()
    // the explanation comes before the system prompt, once the model is ready
    const dialog = await screen.findByRole('dialog', {}, { timeout: 4000 })
    expect(within(dialog).getByText('macOS спросит доступ к микрофону')).toBeInTheDocument()
    expect(fake.recorder.started).toBe(0)
    await user.click(within(dialog).getByRole('button', { name: 'Продолжить' }))
    await screen.findByRole('group', { name: 'Идёт запись' })
    expect(fake.recorder.started).toBe(1)
    expect(localStorage.getItem('lh.voice.explained')).toBe('1')
    expect(called(fake, 'stt_model_download')).toHaveLength(1)
    await user.click(screen.getByRole('button', { name: 'Готово: распознать' }))
    await waitFor(() => expect(screen.queryByRole('group', { name: 'Идёт запись' })).toBeNull())
    // every next time: one tap records, nothing in between
    await user.click(screen.getByRole('button', { name: 'Голосовой ввод' }))
    await screen.findByRole('group', { name: 'Идёт запись' })
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(fake.recorder.started).toBe(2)
  })

  it('explanation_is_skipped_when_the_microphone_is_already_allowed', async () => {
    const perms = navigator.permissions
    Object.defineProperty(navigator, 'permissions', {
      configurable: true,
      value: { query: () => Promise.resolve({ state: 'granted' }) },
    })
    try {
      const { fake } = renderApp({ micExplained: false })
      const user = userEvent.setup()
      await screen.findByRole('combobox', { name: 'Сообщение' })
      await user.click(screen.getByRole('button', { name: 'Голосовой ввод' }))
      await screen.findByRole('group', { name: 'Идёт запись' })
      expect(screen.queryByRole('dialog')).toBeNull()
      expect(fake.recorder.started).toBe(1)
      expect(localStorage.getItem('lh.voice.explained')).toBe('1')
    } finally {
      Object.defineProperty(navigator, 'permissions', { configurable: true, value: perms })
    }
  })

  it('one_tap_dictation_stops_by_itself_after_a_pause', async () => {
    const { fake } = renderApp({ recorder: { levels: [0.04, 0.04, 0.04, 0.8, 0.9, 0.8, 0.9, 0.8, 0.9, 0.8, 0.9], thenSilence: true } })
    const user = userEvent.setup()
    const box = await screen.findByRole('combobox', { name: 'Сообщение' })
    await user.click(screen.getByRole('button', { name: 'Голосовой ввод' }))
    await screen.findByRole('group', { name: 'Идёт запись' })
    // no second tap: the pause after the speech ends the recording
    await waitFor(() => expect(box).toHaveValue(SAID), { timeout: 5000 })
    expect(fake.recorder.stopped).toBe(1)
    expect(called(fake, 'send_message')).toHaveLength(0)
  })

  it('auto_send_sends_the_dictated_text', async () => {
    const { fake } = renderApp({ voiceAutoSend: true, recorder: { levels: [0.04, 0.04, 0.04, 0.8, 0.9, 0.8, 0.9, 0.8, 0.9], thenSilence: true } })
    const user = userEvent.setup()
    await screen.findByRole('combobox', { name: 'Сообщение' })
    await user.click(screen.getByRole('button', { name: 'Голосовой ввод' }))
    await waitFor(() => expect(called(fake, 'send_message').length + called(fake, 'create_thread').length).toBeGreaterThan(0), { timeout: 5000 })
    const sent = [...called(fake, 'send_message'), ...called(fake, 'create_thread')] as { text: string }[]
    expect(sent[0].text).toBe(SAID)
  })

  it('option_space_works_without_focus_in_the_field', async () => {
    const { fake } = renderApp()
    const box = await screen.findByRole('combobox', { name: 'Сообщение' })
    box.blur()
    fireEvent.keyDown(document.body, { key: ' ', code: 'Space', altKey: true })
    await screen.findByRole('group', { name: 'Идёт запись' })
    // a short press: hands-free; a second tap ends it
    fireEvent.keyUp(document.body, { key: ' ', code: 'Space', altKey: true })
    await new Promise((r) => setTimeout(r, 100))
    expect(fake.recorder.stopped).toBe(0)
    fireEvent.keyDown(document.body, { key: ' ', code: 'Space', altKey: true })
    fireEvent.keyUp(document.body, { key: ' ', code: 'Space', altKey: true })
    await waitFor(() => expect(box).toHaveValue(SAID))
  })

  it('option_space_on_a_page_without_a_field_saves_a_thought', async () => {
    const { fake } = renderApp({}, { hash: '#/memory' })
    await screen.findAllByRole('heading', { level: 1 })
    fireEvent.keyDown(document.body, { key: ' ', code: 'Space', altKey: true })
    expect(await screen.findByText('Мысль голосом → во «Входящие»')).toBeInTheDocument()
    await screen.findByRole('group', { name: 'Идёт запись' })
    await new Promise((r) => setTimeout(r, HOLD_MS + 50))
    fireEvent.keyUp(document.body, { key: ' ', code: 'Space', altKey: true })
    await waitFor(() => expect(called(fake, 'inbox_capture')).toEqual([{ text: SAID }]))
    expect((await screen.findAllByRole('button', { name: 'Отменить' })).length).toBeGreaterThan(0)
  })

  it('not_now_never_opens_the_microphone', async () => {
    const { fake } = renderApp({ micExplained: false })
    const user = userEvent.setup()
    await screen.findByRole('combobox', { name: 'Сообщение' })
    await user.click(screen.getByRole('button', { name: 'Голосовой ввод' }))
    const dialog = await screen.findByRole('dialog')
    expect(within(dialog).getByText('macOS спросит доступ к микрофону')).toBeInTheDocument()
    await user.click(within(dialog).getByRole('button', { name: 'Не сейчас' }))
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    expect(fake.recorder.started).toBe(0)
    expect(localStorage.getItem('lh.voice.explained')).toBeNull()
  })

  it('microphone_denied_says_where_to_allow_it', async () => {
    renderApp({ recorder: { deny: true } })
    const user = userEvent.setup()
    await screen.findByRole('combobox', { name: 'Сообщение' })
    await user.click(screen.getByRole('button', { name: 'Голосовой ввод' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('Конфиденциальность и безопасность → Микрофон')
  })

  it('nothing_heard_keeps_the_field', async () => {
    renderApp({ stt: { text: '' } })
    const user = userEvent.setup()
    const box = await screen.findByRole('combobox', { name: 'Сообщение' })
    await user.click(screen.getByRole('button', { name: 'Голосовой ввод' }))
    await user.click(await screen.findByRole('button', { name: 'Готово: распознать' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('Речь не распознана')
    expect(box).toHaveValue('')
  })

  it('dictate_a_thought_into_the_inbox: saved at once with «Отменить»', async () => {
    const { fake } = renderApp({ productivity: true }, { hash: '#/inbox' })
    const user = userEvent.setup()
    const field = await screen.findByRole('textbox', { name: 'Записать мысль…' })
    const form = screen.getByTestId('capture-field')
    await user.click(within(form).getByRole('button', { name: 'Голосовой ввод' }))
    await user.click(await within(form).findByRole('button', { name: 'Готово: распознать' }))
    await waitFor(() => expect(called(fake, 'inbox_capture')).toEqual([{ text: SAID }]))
    expect(field).toHaveValue('')
    await user.click((await screen.findAllByRole('button', { name: 'Отменить' })).at(-1)!)
    await waitFor(() => expect(called(fake, 'inbox_delete')).toHaveLength(1))
  })

  it('dictation_joins_typed_text_in_the_inbox_field', async () => {
    const { fake } = renderApp({ productivity: true }, { hash: '#/inbox' })
    const user = userEvent.setup()
    const field = await screen.findByRole('textbox', { name: 'Записать мысль…' })
    await user.type(field, 'Идея:')
    const form = screen.getByTestId('capture-field')
    await user.click(within(form).getByRole('button', { name: 'Голосовой ввод' }))
    await user.click(await within(form).findByRole('button', { name: 'Готово: распознать' }))
    await waitFor(() => expect(field).toHaveValue(`Идея: ${SAID}`))
    expect(called(fake, 'inbox_capture')).toHaveLength(0)
  })
})
