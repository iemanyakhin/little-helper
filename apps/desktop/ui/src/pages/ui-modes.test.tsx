// Spec: add-ui-modes / ui-modes — every scenario against the fake app bridge.
import { act, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { localDate } from '@/lib/tasks'
import { called, renderApp } from '@/test-utils'

const nav = () => screen.getByRole('navigation', { name: 'Little Helper' })
const ready = () => screen.findByRole('combobox', { name: 'Сообщение' })

const FS_THREAD = {
  id: 'th-1',
  title: 'План',
  events: [
    { type: 'user_message', text: 'Запиши план' },
    { type: 'turn_started', turn_id: 't1', model: 'fake/echo', user_seq: 1 },
    { type: 'tool_call', turn_id: 't1', call_id: 'c1', tool: 'fs_write', args: { path: 'notes/plan.md' } },
    { type: 'approval_requested', turn_id: 't1', call_id: 'c1', tool: 'fs_write', args: { path: 'notes/plan.md' }, risk: 'write' },
    { type: 'approval_resolved', turn_id: 't1', call_id: 'c1', tool: 'fs_write', decision: 'allow_thread' },
    { type: 'tool_result', turn_id: 't1', call_id: 'c1', tool: 'fs_write', content: 'ok', is_error: false, duration_ms: 12 },
    { type: 'assistant_message', turn_id: 't1', text: 'Готово', partial: false },
    { type: 'turn_finished', turn_id: 't1', stop_reason: 'end_turn', usage: { input_tokens: 1200, output_tokens: 40 } },
  ],
}

async function palette(query: string) {
  const user = userEvent.setup()
  await user.keyboard('{Meta>}k{/Meta}')
  const dialog = await screen.findByRole('dialog')
  await user.type(within(dialog).getByRole('combobox'), query)
  return { user, dialog }
}

describe('mode persisted in settings', () => {
  it('mode follows the settings', async () => {
    const { modeStore } = renderApp({ uiMode: 'extended' }, { mode: 'simple' })
    await ready()
    await waitFor(() => expect(modeStore.get()).toBe('extended'))
    expect(await screen.findByTestId('status-bar')).toBeInTheDocument()
  })

  it('switching writes the setting', async () => {
    const { fake } = renderApp({ uiMode: 'simple' })
    await ready()
    const user = userEvent.setup()
    // ⌘K: the mode is a command, not a title bar switch (prototypes v1)
    const p = await palette('расширенный')
    await p.user.click(within(p.dialog).getByRole('option', { name: /Расширенный режим/ }))
    await waitFor(() => expect(called(fake, 'set_ui_mode')).toEqual([{ mode: 'extended' }]))
    expect(fake.settings.values.ui).toEqual({ mode: 'extended' })
    // back to Simple from the Settings page writes again
    await user.click(within(nav()).getByRole('link', { name: 'Настройки' }))
    const group = await screen.findByRole('group', { name: 'Режим интерфейса' })
    expect(within(group).getByRole('button', { name: 'Расширенный' })).toHaveAttribute('aria-pressed', 'true')
    await user.click(within(group).getByRole('button', { name: 'Простой' }))
    await waitFor(() => expect(fake.settings.values.ui).toEqual({ mode: 'simple' }))
  })
})

describe('extended-only screens', () => {
  it('section only in Extended mode', async () => {
    renderApp({ productivity: true }, { mode: 'simple' })
    await ready()
    // the module list arrives after the composer (no fixed order between the two)
    await within(nav()).findByRole('link', { name: 'Сегодня' })
    expect(within(nav()).queryByRole('link', { name: 'Система' })).toBeNull()
    for (const name of ['Сегодня', 'Входящие', 'Чат', 'Проекты', 'Память'])
      expect(within(nav()).getByRole('link', { name })).toBeInTheDocument()
    const { user, dialog } = await palette('журнал работы')
    await user.click(within(dialog).getByRole('option', { name: /^Журнал работы/ }))
    expect(await screen.findByRole('heading', { level: 1, name: 'Журнал работы' })).toBeInTheDocument()
    // Extended adds «Система» with the six screens as tabs, the Simple items stay where they were
    const before = within(nav()).getAllByRole('link').map((l) => l.textContent)
    const p = await palette('расширенный')
    await p.user.click(within(p.dialog).getByRole('option', { name: /Расширенный режим/ }))
    expect(await within(nav()).findByRole('link', { name: 'Система' })).toHaveAttribute('aria-current', 'page')
    const tabs = screen.getByRole('navigation', { name: 'Система' })
    expect(within(tabs).getAllByRole('link').map((l) => l.textContent)).toEqual([
      'Журнал работы',
      'Модели и расход',
      'Разрешения',
      'Навыки и подключения',
      'Доступ других ассистентов',
      'Поиск по памяти: отладка',
    ])
    const after = within(nav()).getAllByRole('link').map((l) => l.textContent)
    expect(after.filter((x) => before.includes(x))).toEqual(before)
  })

  it('open a trace', async () => {
    renderApp({ threads: [FS_THREAD] }, { mode: 'extended', hash: '#/activity' })
    const user = userEvent.setup()
    const row = await screen.findByTestId('activity-row')
    expect(row).toHaveTextContent('готово')
    expect(row).toHaveTextContent('1 200 → 40')
    await user.click(within(row).getByRole('button', { name: 'План' }))
    const trace = screen.getByTestId('trace')
    await waitFor(() => expect(within(trace).getAllByTestId('trace-step').length).toBeGreaterThan(3))
    const types = within(trace)
      .getAllByTestId('trace-step')
      .map((s) => s.dataset.type)
    expect(types).toEqual(expect.arrayContaining(['tool_call', 'approval_requested', 'approval_resolved', 'tool_result']))
    expect(trace).toHaveTextContent('notes/plan.md')
    expect(trace).toHaveTextContent('allow_thread')
  })

  it('cost per model', async () => {
    renderApp(
      {
        usage: {
          days: 30,
          from: '2026-10-03',
          to: '2026-11-01',
          models: [
            { model: 'openrouter/mistral-nemo', turns: 3, input_tokens: 3000, output_tokens: 600, cost_usd: 0.0123 },
            { model: 'chatgpt/gpt-6-luna', turns: 1, input_tokens: 100, output_tokens: 20, cost_usd: null },
          ],
          per_day: [{ date: '2026-11-01', turns: 4, input_tokens: 3100, output_tokens: 620, cost_usd: 0.0123 }],
          total: { turns: 4, input_tokens: 3100, output_tokens: 620, cost_usd: 0.0123 },
          unpriced: ['chatgpt/gpt-6-luna'],
        },
      },
      { mode: 'extended', hash: '#/models' },
    )
    const table = await screen.findByRole('table', { name: 'По моделям' })
    const rows = within(table).getAllByRole('row')
    expect(rows[1]).toHaveTextContent('openrouter/mistral-nemo')
    expect(rows[1]).toHaveTextContent('0,012 $')
    expect(rows[2]).toHaveTextContent('нет цены')
    expect(screen.getByText(/Нет цены для: chatgpt\/gpt-6-luna/)).toBeInTheDocument()
    expect(screen.getByRole('img', { name: /Расход по дням за 30 дней, максимум 0,012 \$/ })).toBeInTheDocument()
    expect(screen.getByRole('list', { name: 'Провайдеры' })).toHaveTextContent('fake')
  })

  it('revoke allow-for-thread', async () => {
    const { fake } = renderApp({ threads: [FS_THREAD] }, { mode: 'extended', hash: '#/permissions' })
    const user = userEvent.setup()
    const grant = await screen.findByTestId('grant')
    expect(grant).toHaveTextContent('fs_write')
    expect(grant).toHaveTextContent('План')
    const tools = screen.getAllByTestId('tool-permission')
    expect(tools.find((r) => r.textContent?.includes('settings_change'))).toHaveTextContent('спрашивает всегда')
    expect(tools.find((r) => r.textContent?.includes('time_now'))).toHaveTextContent('без вопроса')
    await user.click(within(grant).getByRole('button', { name: /Отозвать/ }))
    await waitFor(() => expect(screen.queryByTestId('grant')).toBeNull())
    expect(called(fake, 'revoke_grant')).toEqual([{ threadId: 'th-1', tool: 'fs_write' }])
    expect(fake.events.get('th-1')!.at(-1)).toMatchObject({ type: 'grant_revoked', tool: 'fs_write' })
    expect(screen.getByText('Нет разрешений для разговоров')).toBeInTheDocument()
  })

  it('requests of external clients', async () => {
    renderApp(
      {
        mcpLog: [
          { time: '2026-11-01T10:05:00Z', client: 'cursor', tool: 'memory_propose', query: 'Любит чай', results: 1 },
          { time: '2026-11-01T10:00:00Z', client: 'claude', tool: 'memory_search', query: 'Шарик', results: 2 },
        ],
      },
      { mode: 'extended', hash: '#/mcp' },
    )
    const user = userEvent.setup()
    await waitFor(() => expect(screen.getAllByTestId('mcp-row')).toHaveLength(2))
    expect(screen.getAllByTestId('mcp-row')[1]).toHaveTextContent('memory_search')
    await user.selectOptions(screen.getByRole('combobox', { name: 'Клиент' }), 'cursor')
    expect(screen.getAllByTestId('mcp-row')).toHaveLength(1)
    expect(screen.getByTestId('mcp-row')).toHaveTextContent('Любит чай')
  })

  it('search with scores', async () => {
    const { fake } = renderApp(
      {
        facts: [
          { id: 'f-a', text: 'Собаку зовут Шарик', kind: 'person' },
          { id: 'f-b', text: 'Шарик любит морковку, Шарик рыжий' },
          { id: 'f-c', text: 'Не пьёт кофе' },
        ],
      },
      { mode: 'extended', hash: '#/memdebug' },
    )
    const user = userEvent.setup()
    await user.type(await screen.findByRole('textbox', { name: 'Запрос к памяти' }), 'Шарик рыжий')
    await user.click(screen.getByRole('button', { name: 'Искать' }))
    const hits = await screen.findAllByTestId('hit')
    expect(hits).toHaveLength(2)
    expect(hits[0]).toHaveTextContent('рыжий')
    expect(hits[0]).toHaveTextContent('0,0333')
    expect(called(fake, 'memory_search')[0]).toEqual({ q: 'Шарик рыжий', limit: 20, history: false })
    await user.click(screen.getByRole('button', { name: 'Переиндексировать' }))
    expect(await screen.findByText('Индекс пересобран: 3 фактов')).toBeInTheDocument()
  })
})

describe('today, inbox and actions', () => {
  it('accept a suggestion', async () => {
    const { fake } = renderApp(
      {
        inbox: [
          { id: 'i1', text: 'банк позвонить', channel: 'hotkey' },
          { id: 'i2', text: 'идея для книги' },
        ],
        suggestions: { i1: { kind: 'action', next_action: 'Позвонить в банк', context: '@телефон', reason: 'Звонок' } },
        productivity: true,
      },
      { hash: '#/inbox' },
    )
    const user = userEvent.setup()
    const card = await screen.findByRole('listitem', { name: 'банк позвонить' })
    expect(card).toHaveTextContent('Позвонить в банк')
    expect(within(card).queryByTestId('inbox-extended')).toBeNull()
    await user.click(within(card).getByRole('button', { name: 'Принять' }))
    await waitFor(() => expect(screen.queryByRole('listitem', { name: 'банк позвонить' })).toBeNull())
    expect(screen.getByTestId('inbox-resolved')).toHaveTextContent(/✓ В «Следующие действия»\s*— банк позвонить/)
    expect(called(fake, 'inbox_accept')).toEqual([{ id: 'i1' }])
    // the other item has no suggestion yet: ask for one
    const other = screen.getByRole('listitem', { name: 'идея для книги' })
    await user.click(within(other).getByRole('button', { name: 'Предложить' }))
    expect(await within(other).findByRole('button', { name: 'Принять' })).toBeInTheDocument()
    window.location.hash = '#/actions'
    const group = await screen.findByRole('region', { name: '@телефон' })
    expect(group).toHaveTextContent('Позвонить в банк')
  })

  it('extended inbox shows the model, reason and resolved date', async () => {
    renderApp(
      {
        inbox: [{ id: 'i1', text: 'отчёт до пятницы' }],
        suggestions: {
          i1: { kind: 'action', next_action: 'Написать отчёт', due: { text: 'до пятницы', value: '2026-11-06', display: 'пт, 6 нояб' }, reason: 'Срок указан' },
        },
      },
      { mode: 'extended', hash: '#/inbox' },
    )
    const ext = await screen.findByTestId('inbox-extended')
    expect(ext).toHaveTextContent('fake/echo')
    expect(ext).toHaveTextContent('Срок указан')
    expect(ext).toHaveTextContent('«до пятницы» → 2026-11-06')
  })

  it('today counts', async () => {
    const today = localDate(new Date())
    const { fake } = renderApp(
      {
        inbox: [
          { id: 'i1', text: 'a' },
          { id: 'i2', text: 'b' },
        ],
        tasks: [
          { id: 'k2', title: 'Когда-нибудь потом', contexts: [] },
          { id: 'k1', title: 'Отправить отчёт', contexts: ['@компьютер'], due: { text: 'сегодня', value: today, display: 'сегодня' } },
          { id: 'k3', title: 'Ответ от Олега', status: 'waiting', waiting_on: 'Олег' },
        ],
        stalledProjects: [{ id: 'p1', outcome: 'Ремонт кухни' }],
      },
      { hash: '#/today' },
    )
    expect(await screen.findByText('Во входящих 2')).toBeInTheDocument()
    // the order is the daemon's ranking (`tasks_now`), not picked by the page
    expect(called(fake, 'tasks_now')).toEqual([{ limit: 5 }])
    const now = screen.getAllByTestId('now-item')
    expect(now).toHaveLength(2)
    expect(now[0]).toHaveTextContent('Отправить отчёт')
    expect(now[0]).toHaveTextContent('сегодня')
    expect(now[1]).toHaveTextContent('Когда-нибудь потом')
    expect(screen.getByRole('list', { name: 'Проекты без следующего шага' })).toHaveTextContent('Ремонт кухни')
    expect(screen.getByRole('list', { name: 'Ожидаю' })).toHaveTextContent('Олег — Ответ от Олега')
    expect(screen.queryByText(/Предварительно/)).toBeNull()
  })

  it('extended today shows why an action is ranked', async () => {
    renderApp(
      { tasks: [{ id: 'k1', title: 'Сдать налоги', due: { text: 'вчера', value: '2020-01-01', display: '1 янв' } }] },
      { mode: 'extended', hash: '#/today' },
    )
    const [item] = await screen.findAllByTestId('now-item')
    expect(item).toHaveTextContent('просрочено: 1 янв')
    expect(item).toHaveTextContent('Почему: срок прошёл 2020-01-01 · «вчера»')
  })

  it('actions as a table in Extended mode', async () => {
    renderApp(
      {
        tasks: [
          { id: 'k1', title: 'Купить молоко', contexts: ['@город'], energy: 'low', estimate_min: 15 },
          { id: 'k2', title: 'Починить кран', contexts: ['@дом'] },
        ],
      },
      { mode: 'extended', hash: '#/actions' },
    )
    const table = await screen.findByRole('table', { name: 'Дела' })
    expect(within(table).getAllByRole('row')).toHaveLength(3)
    expect(table).toHaveTextContent('низкая')
    expect(table).toHaveTextContent('15 мин')
    await act(async () => {})
  })
})
