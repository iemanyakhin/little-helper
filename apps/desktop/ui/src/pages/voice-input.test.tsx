// Voice input in the app (change add-voice-input) against the fake app bridge and the fake
// microphone (`window.__LH_FAKE_RECORDER__`). Test names follow the scenarios.
import { fireEvent, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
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

  it('first_recording_downloads_the_model_and_explains_the_prompt', async () => {
    const { fake } = renderApp({ stt: { model: 'missing' }, micExplained: false })
    const user = userEvent.setup()
    await screen.findByRole('combobox', { name: 'Сообщение' })
    await user.click(screen.getByRole('button', { name: 'Голосовой ввод' }))
    const dialog = await screen.findByRole('dialog')
    expect(within(dialog).getByText('Нужна модель распознавания речи')).toBeInTheDocument()
    await user.click(within(dialog).getByRole('button', { name: 'Скачать модель (488 МБ)' }))
    expect(await within(dialog).findByRole('progressbar', { name: 'Скачивание модели' })).toBeInTheDocument()
    // the explanation comes before the system prompt, once the model is ready
    expect(await within(dialog).findByText('macOS спросит доступ к микрофону', {}, { timeout: 4000 })).toBeInTheDocument()
    expect(fake.recorder.started).toBe(0)
    await user.click(within(dialog).getByRole('button', { name: 'Продолжить' }))
    await screen.findByRole('group', { name: 'Идёт запись' })
    expect(fake.recorder.started).toBe(1)
    expect(localStorage.getItem('lh.voice.explained')).toBe('1')
    expect(called(fake, 'stt_model_download')).toHaveLength(1)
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

  it('dictate_a_thought_into_the_inbox: «Записать мысль…» gets the text, Enter stores it', async () => {
    const { fake } = renderApp({ productivity: true }, { hash: '#/inbox' })
    const user = userEvent.setup()
    const field = await screen.findByRole('textbox', { name: 'Записать мысль…' })
    const form = screen.getByTestId('capture-field')
    await user.click(within(form).getByRole('button', { name: 'Голосовой ввод' }))
    await user.click(await within(form).findByRole('button', { name: 'Готово: распознать' }))
    await waitFor(() => expect(field).toHaveValue(SAID))
    expect(called(fake, 'inbox_capture')).toHaveLength(0)
    await user.type(field, '{Enter}')
    await waitFor(() => expect(called(fake, 'inbox_capture')).toEqual([{ text: SAID }]))
  })
})
