// desktop-app scenarios in the new main window, against the fake app bridge (the legacy
// equivalents: tests/legacy/*.test.js and src-tauri/tests/commands.rs).
import { act, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { called, renderApp } from '@/test-utils'

const composer = () => screen.findByRole('combobox', { name: 'Сообщение' })

async function ask(text: string) {
  const user = userEvent.setup()
  await user.type(await composer(), `${text}{Enter}`)
  return user
}

/** The thread list beside the chat (prototype v2, add-chat-organization). */
async function threadList() {
  return screen.findByRole('complementary', { name: 'Разговоры' })
}

describe('startup and service', () => {
  it('daemon down then installed', async () => {
    const { fake } = renderApp({ running: false })
    expect(await screen.findByRole('heading', { name: 'Фоновая служба не запущена' })).toBeInTheDocument()
    await userEvent.setup().click(screen.getByRole('button', { name: 'Запустить службу' }))
    expect(await composer()).toBeInTheDocument()
    expect(called(fake, 'install_service')).toHaveLength(1)
  })

  it('daemon already running', async () => {
    const { fake } = renderApp()
    expect(await composer()).toBeInTheDocument()
    expect(screen.queryByText('Фоновая служба не запущена')).not.toBeInTheDocument()
    expect(called(fake, 'install_service')).toHaveLength(0)
  })

  it('retry finds the daemon started meanwhile', async () => {
    const { fake } = renderApp({ running: false })
    await screen.findByRole('button', { name: 'Повторить' })
    fake.running = true
    await userEvent.setup().click(screen.getByRole('button', { name: 'Повторить' }))
    expect(await composer()).toBeInTheDocument()
  })
})

describe('main window chat', () => {
  it('streamed answer', async () => {
    const { fake } = renderApp({ threads: [{ id: 'old', title: 'Старый разговор', events: [] }] })
    await ask('Привет')
    const log = screen.getByRole('log')
    expect(await within(log).findByTestId('msg-user')).toHaveTextContent('Привет')
    // the answer streams in: first a part, then the whole text
    await waitFor(() => expect(within(log).getByTestId('msg-assistant')).toHaveTextContent(/^.*Отв/))
    await within(log).findByText('Ответ: Привет')
    // the new thread is at the top of the list, and the window shows it
    await waitFor(() => expect(screen.getByRole('heading', { level: 1, name: /Привет/ })).toBeInTheDocument())
    expect(within(await threadList()).getAllByRole('link')[0]).toHaveTextContent('Привет')
    const id = [...fake.threads.keys()].find((k) => k !== 'old')!
    expect(window.location.hash).toBe(`#/chat/${id}`)
    // create → follow → send: the first answer streams from its first delta
    const order = fake.calls.map(([c]) => c).filter((c) => ['create_thread', 'follow', 'send_message'].includes(c))
    expect(order).toEqual(['create_thread', 'follow', 'send_message'])
  })

  it('stop', async () => {
    renderApp({ delay: 10 })
    const user = await ask('Ответь медленно')
    const log = screen.getByRole('log')
    await waitFor(() => expect(within(log).getByTestId('msg-assistant')).toHaveTextContent(/длинный/))
    await user.click(screen.getByRole('button', { name: 'Стоп' }))
    // the turn ends, the partial answer stays visible and is marked as stopped
    await within(log).findByTestId('turn-stopped')
    expect(within(log).getByTestId('msg-assistant')).toHaveTextContent(/длинный/)
    expect(within(log).getAllByText('Остановлено').length).toBeGreaterThan(0)
    expect(screen.queryByRole('button', { name: 'Стоп' })).not.toBeInTheDocument()
  })

  it('errors are shown in human words; the class only in Extended details', async () => {
    renderApp()
    await ask('Покажи ошибку')
    const human = 'Модель не пустила: ключ не подошёл или вход устарел. Войдите заново или замените ключ в Настройках.'
    expect((await screen.findAllByRole('alert'))[0]).toHaveTextContent(human)
    const turn = screen.getByTestId('turn-error')
    expect(turn).toHaveTextContent(human)
    expect(turn).not.toHaveTextContent('[auth]')
    expect(within(turn).getByRole('button', { name: 'Открыть настройки' })).toBeInTheDocument()
    expect(screen.queryByTestId('error-details')).toBeNull()
  })

  it('Extended mode shows the error class under details', async () => {
    renderApp({}, { mode: 'extended' })
    await ask('Покажи ошибку')
    const details = await screen.findByTestId('error-details')
    expect(details).toHaveTextContent('[auth] no key for fake')
  })

  it('reopening a thread shows its full journal', async () => {
    renderApp({
      threads: [
        {
          id: 'th-a',
          title: 'Про чай',
          events: [
            { type: 'user_message', text: 'Что я пью?' },
            { type: 'turn_started', turn_id: 't1', model: 'fake/echo' },
            { type: 'tool_call', turn_id: 't1', call_id: 'c1', tool: 'memory_search', args: { query: 'чай' } },
            { type: 'tool_result', turn_id: 't1', call_id: 'c1', tool: 'memory_search', content: '1 факт', duration_ms: 7 },
            { type: 'assistant_message', turn_id: 't1', text: 'Чай.', partial: false },
            { type: 'turn_finished', turn_id: 't1' },
          ],
        },
      ],
    })
    const user = userEvent.setup()
    await screen.findByRole('complementary', { name: 'Разговоры' })
    await user.click(await within(await threadList()).findByRole('link', { name: /Про чай/ }))
    const log = screen.getByRole('log')
    await within(log).findByText('Чай.')
    expect(within(log).getByText('Что я пью?')).toBeInTheDocument()
    // the tool call is one collapsed line with its status; the result shows when expanded
    const line = within(log).getByTestId('tool-line')
    expect(line).toHaveTextContent(/Искал в памяти\s*· готово · 7 мс/)
    await user.click(within(line).getByRole('button'))
    expect(within(line).getByText('1 факт')).toBeInTheDocument()
  })

  it('model picker: the default is preselected, a chosen model is sent', async () => {
    const { fake } = renderApp()
    const user = userEvent.setup()
    const picker = await screen.findByRole('combobox', { name: 'Модель' })
    await waitFor(() => expect(picker).toHaveDisplayValue('по умолчанию (fake/echo)'))
    await user.selectOptions(picker, 'fake/smart')
    await user.type(await composer(), 'Привет{Enter}')
    await waitFor(() => expect(called(fake, 'send_message')).toHaveLength(1))
    expect(called(fake, 'send_message')[0]).toMatchObject({ model: 'fake/smart' })
  })

  it('Shift+Enter makes a new line instead of sending', async () => {
    const { fake } = renderApp()
    const user = userEvent.setup()
    await user.type(await composer(), 'раз{Shift>}{Enter}{/Shift}два')
    expect(await composer()).toHaveValue('раз\nдва')
    expect(called(fake, 'send_message')).toHaveLength(0)
  })
})

describe('approval cards', () => {
  it('approve a write', async () => {
    const { fake } = renderApp()
    const user = await ask('Запиши файл')
    const card = await screen.findByTestId('approval')
    expect(card).toHaveAttribute('data-status', 'pending')
    expect(within(card).getByRole('heading', { name: 'Записать файл notes/plan.md' })).toBeInTheDocument()
    expect(card).toHaveTextContent('изменение данных')
    expect(within(card).getByTestId('diff')).toHaveTextContent('notes/plan.md')
    // the tool line waits below the card, not shown as running
    expect(screen.getByTestId('tool-line')).toHaveTextContent('ждёт разрешения')
    await user.click(within(card).getByRole('button', { name: 'Разрешить' }))
    await waitFor(() => expect(card).toHaveAttribute('data-status', 'allowed'))
    expect(card).toHaveTextContent('Разрешено')
    await screen.findByText('Готово: файл записан.')
    expect(called(fake, 'resolve_approval')[0]).toMatchObject({ decision: 'allow' })
  })

  it('deny', async () => {
    renderApp()
    const user = await ask('Запиши файл')
    const card = await screen.findByTestId('approval')
    await user.click(within(card).getByRole('button', { name: 'Отклонить' }))
    await waitFor(() => expect(card).toHaveAttribute('data-status', 'denied'))
    await screen.findByText('Не стал менять файл.')
    expect(screen.getByTestId('tool-line')).toHaveTextContent('ошибка')
  })

  it('allow for this thread', async () => {
    const { fake } = renderApp()
    const user = await ask('Запиши файл')
    const card = await screen.findByTestId('approval')
    await user.click(within(card).getByRole('button', { name: 'Разрешать в этом разговоре' }))
    await waitFor(() => expect(card).toHaveAttribute('data-status', 'allowed-thread'))
    await screen.findByText('Готово: файл записан.')
    expect(called(fake, 'resolve_approval')[0]).toMatchObject({ decision: 'allow_thread' })
    // the next write in this thread does not ask again
    await user.type(await composer(), 'Ещё раз запиши файл{Enter}')
    await waitFor(() => expect(screen.getAllByText('Готово: файл записан.')).toHaveLength(2))
    expect(screen.getAllByTestId('approval')).toHaveLength(1)
  })

  it('approval from the keyboard (⌘Enter)', async () => {
    const { fake } = renderApp()
    const user = await ask('Запиши файл')
    const card = await screen.findByTestId('approval')
    await waitFor(() => expect(card).toHaveFocus())
    await user.keyboard('{Meta>}{Enter}{/Meta}')
    await waitFor(() => expect(card).toHaveAttribute('data-status', 'allowed'))
    expect(called(fake, 'resolve_approval')).toHaveLength(1)
  })

  it('memory_remember card shows the fact and its kind', async () => {
    renderApp()
    await ask('Запомни это')
    const card = await screen.findByTestId('approval')
    expect(within(card).getByRole('heading')).toHaveTextContent('Запомнить факт (предпочтение)')
    expect(card).toHaveTextContent('Не пьёт кофе')
  })

  it('pending approvals are shown after reopening the thread', async () => {
    renderApp({
      threads: [
        {
          id: 'th-p',
          title: 'Ждёт',
          events: [
            { type: 'user_message', text: 'x' },
            { type: 'turn_started', turn_id: 't', model: 'm' },
            { type: 'tool_call', turn_id: 't', call_id: 'c', tool: 'shell', args: { cmd: 'ls' } },
            { type: 'approval_requested', turn_id: 't', call_id: 'c', tool: 'shell', args: { cmd: 'ls' }, risk: 'external', details: 'ls\nпапка: ~/x' },
          ],
        },
      ],
    }, { hash: '#/chat/th-p' })
    const card = await screen.findByTestId('approval')
    expect(card).toHaveAttribute('data-status', 'pending')
    expect(card).toHaveTextContent('действие вовне')
    expect(card).toHaveTextContent('папка: ~/x')
  })

  it('approval shows the raw arguments in Extended mode only', async () => {
    renderApp({}, { mode: 'extended' })
    await ask('Запиши файл')
    const card = await screen.findByTestId('approval')
    expect(within(card).getByTestId('approval-extended')).toHaveTextContent('"path": "notes/plan.md"')
  })
})

describe('memory usage in chat', () => {
  it('facts shown under an answer', async () => {
    const { fake } = renderApp({ facts: [{ id: 'f-a', text: 'Собаку зовут Шарик' }, { id: 'f-b', text: 'Шарик любит морковку' }] })
    const user = await ask('Что любит Шарик?')
    const line = await screen.findByRole('button', { name: /Использованы факты \(2\)/ })
    expect(line).toHaveAttribute('aria-expanded', 'false')
    expect(called(fake, 'memory_get')).toHaveLength(0)
    await user.click(line)
    const used = screen.getByTestId('used-facts')
    await within(used).findByRole('button', { name: 'Собаку зовут Шарик' })
    expect(within(used).getByRole('button', { name: 'Шарик любит морковку' })).toBeInTheDocument()
    // a link opens the fact on the Memory screen
    await user.click(within(used).getByRole('button', { name: 'Собаку зовут Шарик' }))
    expect(window.location.hash).toBe('#/memory/f-a')
    const fact = await screen.findByText('Собаку зовут Шарик', { selector: 'p' })
    expect(fact.closest('[data-fact]')).toHaveAttribute('aria-current', 'true')
  })
})

describe('first-run default model', () => {
  it('asks for a default model, usable models first', async () => {
    const { fake } = renderApp({ defaultModel: null })
    const dialog = await screen.findByRole('dialog', { name: 'Выберите модель по умолчанию' })
    const select = within(dialog).getByRole('combobox')
    expect(select).toHaveDisplayValue('fake/echo')
    expect(within(dialog).getByRole('option', { name: 'openai/gpt-5 (нет ключа)' })).toBeInTheDocument()
    await userEvent.setup().click(within(dialog).getByRole('button', { name: 'Сохранить' }))
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
    expect(fake.settings.default_model).toBe('fake/echo')
  })

  it('choose-model from the quick ask window opens the choice', async () => {
    const { fake } = renderApp()
    await composer()
    act(() => fake.emit('choose-model', null))
    expect(await screen.findByRole('dialog', { name: 'Выберите модель по умолчанию' })).toBeInTheDocument()
  })

  it('open-thread from the quick ask window opens that thread', async () => {
    const { fake } = renderApp({
      threads: [{ id: 'th-q', title: 'Из быстрого вопроса', events: [{ type: 'user_message', text: 'Сколько будет 2+2?' }] }],
    })
    await composer()
    act(() => fake.emit('open-thread', 'th-q'))
    expect(await within(screen.getByRole('log')).findByText('Сколько будет 2+2?')).toBeInTheDocument()
    expect(window.location.hash).toBe('#/chat/th-q')
  })
})

describe('composer context (composer-context)', () => {
  const menu = () => screen.findByRole('listbox', { name: 'Подсказки' })

  it('slash menu keyboard nav runs a command without the model', async () => {
    const { fake } = renderApp({ productivity: true })
    const user = userEvent.setup()
    const box = await composer()
    await user.type(box, '/')
    const list = await menu()
    const options = within(list).getAllByRole('option')
    expect(options[0]).toHaveAttribute('aria-selected', 'true')
    expect(box).toHaveAttribute('aria-activedescendant', options[0].id)
    await user.keyboard('{ArrowDown}')
    expect(options[1]).toHaveAttribute('aria-selected', 'true')
    await user.keyboard('{ArrowUp}{Enter}')
    expect(box).toHaveValue('/capture ')
    await user.type(box, 'купить молоко{Enter}')
    expect(await screen.findByTestId('local-note')).toHaveTextContent('Записано во Входящие: «купить молоко»')
    expect(called(fake, 'inbox_capture')[0]).toEqual({ text: 'купить молоко' })
    expect(called(fake, 'send_message')).toHaveLength(0)
  })

  it('module-gated commands hidden, unknown command is text', async () => {
    const { fake } = renderApp()
    const user = userEvent.setup()
    const box = await composer()
    await user.type(box, '/')
    const names = within(await menu())
      .getAllByRole('option')
      .map((o) => o.textContent)
    expect(names.some((n) => n?.startsWith('/brief'))).toBe(false)
    expect(names.some((n) => n?.startsWith('/remember'))).toBe(true)
    await user.type(box, 'foo bar{Escape}{Enter}')
    await waitFor(() => expect(called(fake, 'send_message')).toHaveLength(1))
    expect(called(fake, 'send_message')[0]).toMatchObject({ text: '/foo bar' })
  })

  it('choosing a tool sends a tool hint', async () => {
    const { fake } = renderApp()
    const user = userEvent.setup()
    const box = await composer()
    await user.type(box, '/note')
    expect(within(await menu()).getByRole('option', { name: /note_write/ })).toHaveAttribute('aria-selected', 'true')
    await user.keyboard('{Enter}')
    expect(screen.getByRole('list', { name: 'Приложено к сообщению' })).toHaveTextContent('Инструмент: Записать заметку')
    await user.type(box, 'запиши молоко{Enter}')
    await waitFor(() => expect(called(fake, 'send_message')).toHaveLength(1))
    expect(called(fake, 'send_message')[0]).toMatchObject({ text: 'запиши молоко', toolHint: 'note_write' })
  })

  it('@ picker groups, private fact locked, chips sent as refs', async () => {
    const { fake } = renderApp({
      productivity: true,
      tasks: [{ id: 'a1', title: 'Позвонить в телефонную компанию', contexts: ['@телефон'] }],
      facts: [
        { id: 'f1', text: 'Телефон мамы в записной книжке' },
        { id: 'f2', text: 'Телефон врача', private: true },
      ],
    })
    const user = userEvent.setup()
    const box = await composer()
    await user.type(box, 'что с @теле')
    const list = await menu()
    expect(within(list).getAllByRole('group').map((g) => g.getAttribute('aria-labelledby') && within(g).getAllByRole('presentation')[0].textContent)).toEqual([
      'Задачи',
      'Контексты',
      'Память',
    ])
    const locked = within(list).getByRole('option', { name: /Телефон врача/ })
    expect(locked).toHaveAttribute('aria-disabled', 'true')
    expect(locked).toHaveAttribute('title', 'Личный факт: отправляется только локальной модели')
    // Enter picks the first (the task); the private fact is skipped by the arrows
    await user.keyboard('{Enter}')
    expect(box).toHaveValue('что с ')
    await user.type(box, '@теле')
    await menu()
    await user.keyboard('{ArrowUp}')
    expect(within(await menu()).getByRole('option', { name: /Телефон мамы/ })).toHaveAttribute('aria-selected', 'true')
    await user.keyboard('{Enter}')
    const chips = screen.getByRole('list', { name: 'Приложено к сообщению' })
    expect(within(chips).getAllByRole('listitem')).toHaveLength(2)
    await user.type(box, '?{Enter}')
    await waitFor(() => expect(called(fake, 'send_message')).toHaveLength(1))
    expect(called(fake, 'send_message')[0]).toMatchObject({
      contextRefs: [
        { kind: 'task', id: 'a1' },
        { kind: 'fact', id: 'f1' },
      ],
    })
    expect(screen.queryByRole('list', { name: 'Приложено к сообщению' })).toBeNull()
  })

  it('GTD context chip filters /now', async () => {
    const { fake } = renderApp({
      productivity: true,
      tasks: [
        { id: 'a1', title: 'Позвонить маме', contexts: ['@телефон'] },
        { id: 'a2', title: 'Купить хлеб', contexts: ['@город'] },
      ],
    })
    const user = userEvent.setup()
    const box = await composer()
    await user.type(box, '/now @теле')
    // `/now …` already has a space: no slash menu, but the `@` picker opens
    const opt = within(await menu()).getByRole('option', { name: /@телефон/ })
    await user.click(opt)
    expect(screen.getByRole('list', { name: 'Приложено к сообщению' })).toHaveTextContent('Фильтр: @телефон')
    await user.keyboard('{Enter}')
    const note = await screen.findByTestId('local-note')
    expect(note).toHaveTextContent('Позвонить маме')
    expect(note).not.toHaveTextContent('Купить хлеб')
    expect(called(fake, 'tasks_now')[0]).toMatchObject({ contexts: ['@телефон'] })
  })

  it('project picker links a new thread before its first message', async () => {
    const { fake } = renderApp({ productivity: true, projects: [{ id: 'p1', outcome: 'Запустить сайт' }] })
    const user = userEvent.setup()
    await composer()
    // one picker: the header chip (nav-v2 dropped the composer's duplicate)
    await user.click(await screen.findByRole('button', { name: 'Проект разговора: Без проекта' }))
    await user.click(await screen.findByRole('button', { name: 'Запустить сайт' }))
    expect(screen.getByRole('button', { name: 'Проект разговора: Запустить сайт' })).toBeInTheDocument()
    await waitFor(() => expect(screen.queryByRole('list', { name: 'Выбрать проект' })).toBeNull())
    await ask('что дальше?')
    await waitFor(() => expect(called(fake, 'send_message')).toHaveLength(1))
    const order = fake.calls.map(([c]) => c).filter((c) => c === 'set_thread_project' || c === 'send_message')
    expect(order).toEqual(['set_thread_project', 'send_message'])
    // the outcome stays on the composer's chip; the list groups by workspace project
    expect(within(await threadList()).getAllByRole('link')[0]).toHaveTextContent('что дальше?')
  })
})
