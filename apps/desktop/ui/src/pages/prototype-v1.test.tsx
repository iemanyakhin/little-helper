// Screens matched to prototypes v1 (redesign-desktop-shell "Prototype layout"; add-ui-modes;
// add-clarify-split in the Inbox), against the fake app bridge.
import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { called, renderApp } from '@/test-utils'

const SPLIT = {
  productivity: true,
  inbox: [
    { id: 'i1', text: 'купить подарок маме до пятницы, позвонить Олегу насчёт договора после обеда', channel: 'telegram' },
    { id: 'i2', text: 'идея для книги' },
  ],
  suggestions: {
    i1: {
      kind: 'action',
      next_action: 'Купить подарок маме',
      context: '@город',
      due: { text: 'до пятницы', value: '2026-11-06', display: 'пт, 6 нояб' },
      parts: [
        { text: 'купить подарок маме до пятницы', kind: 'action', next_action: 'Купить подарок маме', context: '@город', due: { text: 'до пятницы', value: '2026-11-06', display: 'пт, 6 нояб' } },
        { text: 'позвонить Олегу насчёт договора после обеда', kind: 'action', next_action: 'Позвонить Олегу насчёт договора', context: '@телефон', warnings: ['время «после обеда» не распознано'] },
      ],
    },
    i2: { kind: 'someday', next_action: 'Написать книгу', incomplete: true, warnings: ['не попало в предложение: «для»'] },
  },
}

describe('inbox: split suggestions (add-clarify-split)', () => {
  it('a card shows every part; accept takes all parts in one step', async () => {
    const { fake } = renderApp(SPLIT, { hash: '#/inbox' })
    const user = userEvent.setup()
    const card = await screen.findByRole('listitem', { name: /купить подарок маме/ })
    const parts = within(card).getAllByTestId('inbox-part')
    expect(parts).toHaveLength(2)
    expect(parts[0]).toHaveTextContent('часть 1 из 2')
    expect(parts[0]).toHaveTextContent('Купить подарок маме')
    expect(parts[0]).toHaveTextContent('пт, 6 нояб')
    expect(parts[1]).toHaveTextContent('Позвонить Олегу насчёт договора')
    expect(parts[1]).toHaveTextContent('@телефон')
    expect(within(parts[1]).getByRole('note')).toHaveTextContent('время «после обеда» не распознано')
    await user.click(within(card).getByRole('button', { name: 'Принять все 2' }))
    await waitFor(() => expect(called(fake, 'inbox_accept')).toEqual([{ id: 'i1' }]))
    const titles = [...fake.tasks.values()].map((x) => x.title)
    expect(titles).toEqual(['Купить подарок маме', 'Позвонить Олегу насчёт договора'])
  })

  it('edit one part: the accept carries parts=[{part: N, edit}]', async () => {
    const { fake } = renderApp(SPLIT, { hash: '#/inbox' })
    const user = userEvent.setup()
    const card = await screen.findByRole('listitem', { name: /купить подарок маме/ })
    await user.click(within(card).getByRole('button', { name: 'Изменить: часть 2 из 2' }))
    const what = within(card).getByRole('textbox', { name: 'Формулировка' })
    await user.clear(what)
    await user.type(what, 'Позвонить Олегу про договор')
    await user.click(within(card).getByRole('button', { name: 'Сохранить и принять все' }))
    await waitFor(() => expect(called(fake, 'inbox_accept')).toHaveLength(1))
    expect(called(fake, 'inbox_accept')[0]).toEqual({
      id: 'i1',
      request: { parts: [{ part: 2, edit: { next_action: 'Позвонить Олегу про договор' } }] },
    })
    expect([...fake.tasks.values()].map((x) => x.title)).toContain('Позвонить Олегу про договор')
  })

  it('reject one part: the rest of the card stays', async () => {
    const { fake } = renderApp(SPLIT, { hash: '#/inbox' })
    const user = userEvent.setup()
    const card = await screen.findByRole('listitem', { name: /купить подарок маме/ })
    await user.click(within(within(card).getAllByTestId('inbox-part')[0]).getByRole('button', { name: 'Убрать эту часть' }))
    await waitFor(() => expect(within(card).getAllByTestId('inbox-part')).toHaveLength(1))
    expect(called(fake, 'inbox_reject')).toEqual([{ id: 'i1', part: 1 }])
    expect(within(card).getByTestId('inbox-part')).toHaveTextContent('Позвонить Олегу насчёт договора')
    expect(within(card).getByRole('button', { name: 'Принять' })).toBeInTheDocument()
  })

  it('an incomplete card is flagged and left out of «accept all»', async () => {
    const { fake } = renderApp(SPLIT, { hash: '#/inbox' })
    const user = userEvent.setup()
    const book = await screen.findByRole('listitem', { name: 'идея для книги' })
    expect(within(book).getByTestId('inbox-incomplete')).toHaveTextContent('Не всё из записи попало в предложение')
    // one complete card: no batch button; accept it, the incomplete one stays
    expect(screen.queryByRole('button', { name: 'Принять все предложения' })).toBeNull()
    await user.click(within(book).getByRole('button', { name: 'Принять' }))
    await waitFor(() => expect(called(fake, 'inbox_accept')).toEqual([{ id: 'i2' }]))
  })

  it('«accept all» skips incomplete cards', async () => {
    const { fake } = renderApp(
      {
        ...SPLIT,
        inbox: [...SPLIT.inbox, { id: 'i3', text: 'молоко' }],
        suggestions: { ...SPLIT.suggestions, i3: { kind: 'action', next_action: 'Купить молоко' } },
      },
      { hash: '#/inbox' },
    )
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Принять все предложения' }))
    await waitFor(() => expect(called(fake, 'inbox_accept')).toHaveLength(2))
    expect(called(fake, 'inbox_accept').map((a) => (a as { id: string }).id)).toEqual(['i1', 'i3'])
    expect(screen.getByRole('listitem', { name: 'идея для книги' })).toBeInTheDocument()
  })
})

describe('today and actions: rows of prototypes v1', () => {
  it('ticking an action marks it done in the daemon', async () => {
    const { fake } = renderApp(
      { productivity: true, tasks: [{ id: 'k1', title: 'Отправить отчёт', contexts: ['@компьютер'], estimate_min: 25 }] },
      { hash: '#/today' },
    )
    const user = userEvent.setup()
    const row = (await screen.findAllByTestId('now-item'))[0]
    expect(row).toHaveTextContent('@компьютер')
    expect(row).toHaveTextContent('25 мин')
    await user.click(within(row).getByRole('checkbox', { name: 'Сделано: Отправить отчёт' }))
    await waitFor(() => expect(called(fake, 'task_complete')).toEqual([{ id: 'k1' }]))
    expect(fake.tasks.get('k1')!.status).toBe('done')
    expect(within(row).getByRole('checkbox')).toBeChecked()
  })

  it('context filter and the Waiting / Someday lists', async () => {
    renderApp(
      {
        productivity: true,
        tasks: [
          { id: 'k1', title: 'Купить молоко', contexts: ['@город'] },
          { id: 'k2', title: 'Починить кран', contexts: ['@дом'] },
          { id: 'k3', title: 'Смета', status: 'waiting', waiting_on: 'Олег' },
        ],
      },
      { hash: '#/actions' },
    )
    const user = userEvent.setup()
    const filter = await screen.findByRole('group', { name: 'Контекст' })
    await user.click(within(filter).getByRole('button', { name: '@дом' }))
    expect(screen.getAllByTestId('action')).toHaveLength(1)
    expect(screen.getByTestId('action')).toHaveTextContent('Починить кран')
    await user.click(screen.getByRole('button', { name: 'Ожидаю · 1' }))
    expect(screen.getByRole('list', { name: 'Ожидаю' })).toHaveTextContent('Олег — Смета')
  })
})

describe('chat: meta line and activity of prototypes v1', () => {
  const THREAD = {
    id: 'th-m',
    title: 'Отчёт',
    events: [
      { type: 'user_message', text: 'План?' },
      { type: 'turn_started', turn_id: 't', model: 'chatgpt/gpt-6-luna' },
      { type: 'memory_context', turn_id: 't', fact_ids: ['f-a'] },
      { type: 'tool_call', turn_id: 't', call_id: 'c1', tool: 'memory_search', args: { query: 'план' } },
      { type: 'tool_result', turn_id: 't', call_id: 'c1', tool: 'memory_search', content: '1', is_error: false, duration_ms: 120 },
      { type: 'tool_call', turn_id: 't', call_id: 'c2', tool: 'fs_read', args: { path: 'q4.csv' } },
      { type: 'tool_result', turn_id: 't', call_id: 'c2', tool: 'fs_read', content: '12 rows', is_error: false, duration_ms: 40 },
      { type: 'assistant_message', turn_id: 't', text: 'План:\n\n1. **Итоги**\n2. Риски', partial: false },
      { type: 'turn_finished', turn_id: 't', usage: { input_tokens: 2310, output_tokens: 640 } },
    ],
  }

  it('tool calls of a turn are one activity line; the answer renders lists and bold', async () => {
    renderApp({ facts: [{ id: 'f-a', text: 'Факт' }], threads: [THREAD] }, { hash: '#/chat/th-m' })
    const user = userEvent.setup()
    const activity = await screen.findByTestId('activity')
    expect(activity).toHaveTextContent('Искал в памяти · Прочитал файл — 2 шага, 0,2 с')
    await user.click(within(activity).getByRole('button', { name: /Искал в памяти/ }))
    expect(within(activity).getAllByTestId('tool-line')).toHaveLength(2)
    const answer = screen.getByTestId('msg-assistant')
    expect(within(answer).getByRole('list')).toHaveTextContent('Итоги')
    expect(within(answer).getByText('Итоги').tagName).toBe('B')
    expect(screen.getByRole('button', { name: /Использованы факты \(1\)/ })).toBeInTheDocument()
    // Simple mode: no model and tokens
    expect(screen.queryByTestId('turn-meta')).toBeNull()
  })

  it('Extended mode adds model · tokens · time to the meta line and the thread total', async () => {
    renderApp({ facts: [{ id: 'f-a', text: 'Факт' }], threads: [THREAD] }, { hash: '#/chat/th-m', mode: 'extended' })
    const meta = await screen.findByTestId('turn-meta')
    expect(meta).toHaveTextContent(/^chatgpt\/gpt-6-luna · 2 310 → 640 ток\. · \d+(,\d)? с$/)
    expect(screen.getByText('итог треда: 2 950 ток.')).toBeInTheDocument()
  })

  it('Esc in the composer stops a running answer', async () => {
    const { fake } = renderApp({ delay: 20 })
    const user = userEvent.setup()
    const box = await screen.findByRole('combobox', { name: 'Сообщение' })
    await user.type(box, 'Ответь медленно{Enter}')
    await screen.findByRole('button', { name: /Стоп/ })
    await user.type(box, '{Escape}')
    await waitFor(() => expect(called(fake, 'stop')).toHaveLength(1))
  })
})

describe('status bar (Extended)', () => {
  it('lhd, the default model, today’s spend and the memory size when the daemon reports them', async () => {
    renderApp(
      {
        uiMode: 'extended',
        facts: [{ text: 'a' }, { text: 'b' }],
        usage: {
          days: 1,
          from: '2026-11-01',
          to: '2026-11-01',
          models: [],
          per_day: [],
          total: { turns: 2, input_tokens: 10, output_tokens: 5, cost_usd: 0.41 },
          unpriced: [],
        },
      },
      { mode: 'extended' },
    )
    const bar = await screen.findByTestId('status-bar')
    await waitFor(() => expect(bar).toHaveTextContent('память: 2 факта'))
    expect(bar).toHaveTextContent('lhd работает')
    expect(bar).toHaveTextContent('fake/echo')
    expect(bar).toHaveTextContent('сегодня 0,41 $')
  })

  it('no spend is shown when the daemon has no prices', async () => {
    renderApp({ uiMode: 'extended' }, { mode: 'extended' })
    const bar = await screen.findByTestId('status-bar')
    await waitFor(() => expect(bar).toHaveTextContent('память: 0 фактов'))
    expect(bar).not.toHaveTextContent('сегодня')
  })
})
