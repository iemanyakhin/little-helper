// UX P1 in the app (changes undoable-actions UI, nav-v2, quick-capture-field, memory-ux-p1,
// people-ux-p1) against the fake app bridge. Test names follow the scenarios.
import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { called, renderApp } from '@/test-utils'
import { PEOPLE } from '@/testing/people-fixtures'
import { APP, REPORT } from '@/testing/projects-fixtures'

const LATER = '2099-01-01T00:00:00Z'
const done = (call: string, summary: string, tool = 'task_add', undo: string | null = `u-${call}`) => ({
  type: 'action_done',
  turn_id: 't1',
  call_id: call,
  tool,
  summary,
  ...(undo ? { undo_id: undo, expires_at: LATER } : {}),
})

describe('undoable actions in the chat (undoable-actions)', () => {
  it('done_lines_undo: one line per action, «Отменить» and «Отменить всё»', async () => {
    const { fake } = renderApp(
      {
        threads: [
          {
            id: 'th1',
            title: 'Встреча с Иваном',
            events: [
              { type: 'user_message', text: 'Встретил Ивана, напомни в пятницу и добавь задачу' },
              { type: 'turn_started', turn_id: 't1', model: 'fake/echo' },
              done('c1', 'Записал встречу: Иван Петров'),
              done('c2', 'Напомню в пт, 5 дек., 10:00'),
              done('c3', 'Добавил дело: Найти портфолио', 'task_add'),
              done('c4', 'Уже помню: Иван ищет дизайнера', 'memory_remember', null),
              { type: 'assistant_message', turn_id: 't1', text: 'Готово.' },
              { type: 'turn_finished', turn_id: 't1' },
            ],
          },
        ],
      },
      { hash: '#/chat/th1' },
    )
    const user = userEvent.setup()
    const block = await screen.findByTestId('done-lines')
    expect(within(block).getAllByTestId('done-line').map((l) => l.textContent)).toEqual([
      '✓Записал встречу: Иван ПетровОтменить',
      '✓Напомню в пт, 5 дек., 10:00Отменить',
      '✓Добавил дело: Найти портфолиоОтменить',
      '✓Уже помню: Иван ищет дизайнера',
    ])
    expect(screen.queryByTestId('approval')).toBeNull()
    await user.click(within(block).getByRole('button', { name: 'Отменить: Записал встречу: Иван Петров' }))
    await waitFor(() => expect(within(block).getAllByTestId('done-line')[0]).toHaveTextContent('Отменено'))
    expect(called(fake, 'undo_action')).toEqual([{ id: 'u-c1' }])
    await user.click(within(block).getByRole('button', { name: 'Отменить всё' }))
    await waitFor(() => expect(called(fake, 'undo_action')).toHaveLength(3))
    await waitFor(() => expect(within(block).queryByRole('button', { name: /^Отменить/ })).toBeNull())
  })

  it('office_edit_undo_button: an approved document edit offers «Отменить»', async () => {
    const { fake } = renderApp(
      {
        threads: [
          {
            id: 'th1',
            title: 'Отчёт',
            events: [
              { type: 'turn_started', turn_id: 't1', model: 'fake/echo' },
              done('c1', 'Изменил документ budget.xlsx', 'office_edit', 'u-office'),
              { type: 'turn_finished', turn_id: 't1' },
            ],
          },
        ],
      },
      { hash: '#/chat/th1' },
    )
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Отменить: Изменил документ budget.xlsx' }))
    await waitFor(() => expect(called(fake, 'undo_action')).toEqual([{ id: 'u-office' }]))
  })

  it('batched_approval_card: one card per model step, «Разрешать в этом проекте»', async () => {
    const ask = (call: string, path: string) => ({
      type: 'approval_requested',
      turn_id: 't1',
      call_id: call,
      tool: 'fs_write',
      args: { path },
      risk: 'write',
      batch: { id: 'b1', size: 2 },
      project: 'Отчёт',
    })
    const { fake } = renderApp(
      {
        workspaces: [REPORT, APP],
        threads: [
          {
            id: 'th1',
            title: 'Отчёт Q4',
            workspace_id: 'ws-report',
            events: [
              { type: 'turn_started', turn_id: 't1', model: 'fake/echo' },
              { type: 'tool_call', turn_id: 't1', call_id: 'c1', tool: 'fs_write', args: { path: 'a.md' } },
              { type: 'tool_call', turn_id: 't1', call_id: 'c2', tool: 'fs_write', args: { path: 'b.md' } },
              ask('c1', 'a.md'),
              ask('c2', 'b.md'),
            ],
          },
        ],
      },
      { hash: '#/chat/th1' },
    )
    const user = userEvent.setup()
    const card = await screen.findByTestId('approval-batch')
    expect(screen.queryByTestId('approval')).toBeNull()
    expect(card).toHaveTextContent('Нужно ваше решение: 2 действия')
    expect(within(within(card).getByTestId('batch-items')).getAllByRole('listitem')).toHaveLength(2)
    expect(within(card).getByRole('button', { name: /Разрешить все \(2\)/ })).toBeInTheDocument()
    expect(within(card).queryByRole('button', { name: 'Разрешать в этом разговоре' })).toBeNull()
    await user.click(within(card).getByRole('button', { name: 'Разрешать в этом проекте' }))
    await waitFor(() => expect(called(fake, 'resolve_approval')).toHaveLength(2))
    expect(called(fake, 'resolve_approval').map((c) => (c as { decision: string }).decision)).toEqual(['allow_project', 'allow_project'])
    await waitFor(() => expect(screen.getAllByTestId('approval').map((a) => a.getAttribute('data-status'))).toEqual(['allowed-project', 'allowed-project']))
  })

  it('batched_approval_one_by_one: the usual cards on request', async () => {
    const ask = (call: string) => ({ type: 'approval_requested', turn_id: 't1', call_id: call, tool: 'fs_write', args: { path: `${call}.md` }, risk: 'write', batch: { id: 'b1', size: 2 } })
    const { fake } = renderApp(
      { threads: [{ id: 'th1', title: 'Т', events: [{ type: 'turn_started', turn_id: 't1', model: 'fake/echo' }, ask('c1'), ask('c2')] }] },
      { hash: '#/chat/th1' },
    )
    const user = userEvent.setup()
    const card = await screen.findByTestId('approval-batch')
    expect(within(card).getByRole('button', { name: 'Разрешать в этом разговоре' })).toBeInTheDocument()
    await user.click(within(card).getByRole('button', { name: 'По одному' }))
    const cards = await screen.findAllByTestId('approval')
    expect(cards).toHaveLength(2)
    await user.click(within(cards[1]).getByRole('button', { name: /Отклонить/ }))
    await waitFor(() => expect(called(fake, 'resolve_approval')).toEqual([{ threadId: 'th1', callId: 'c2', decision: 'deny' }]))
  })

  it('project_grants_listed_and_revoked on the Permissions tab', async () => {
    const { fake } = renderApp(
      { workspaces: [REPORT, APP], projectGrants: [{ workspace_id: 'ws-report', tool: 'fs_write', granted_at: '2026-12-03T10:00:00Z' }] },
      { hash: '#/permissions', mode: 'extended' },
    )
    const user = userEvent.setup()
    const row = await screen.findByTestId('project-grant')
    expect(row).toHaveTextContent('Отчёт')
    await user.click(within(row).getByRole('button', { name: /Отозвать/ }))
    await waitFor(() => expect(screen.queryByTestId('project-grant')).toBeNull())
    expect(called(fake, 'revoke_project_grant')).toEqual([{ workspaceId: 'ws-report', tool: 'fs_write' }])
  })
})

describe('navigation v2 (nav-v2)', () => {
  it('new_chat_inherits_project: ⌘N in a project chat starts the next one in that project', async () => {
    renderApp({ workspaces: [REPORT], threads: [{ id: 'th1', title: 'Смета', workspace_id: 'ws-report', events: [{ type: 'user_message', text: 'смета' }] }] }, { hash: '#/chat/th1' })
    const user = userEvent.setup()
    await screen.findByRole('button', { name: 'Проект разговора: Отчёт' })
    await user.keyboard('{Meta>}n{/Meta}')
    await waitFor(() => expect(window.location.hash).toBe('#/chat/new/ws-report'))
  })

  it('composer_has_no_project_picker: the header chip is the only one', async () => {
    renderApp({ productivity: true, projects: [{ id: 'p1', outcome: 'Запустить сайт' }] })
    await screen.findByRole('combobox', { name: 'Сообщение' })
    expect(screen.queryByRole('button', { name: /Выбрать проект$/ })).toBeNull()
    expect(screen.getByRole('button', { name: 'Проект разговора: Без проекта' })).toBeInTheDocument()
  })

  it('today_links: «Все дела» and the «Итоги недели» card', async () => {
    renderApp({ productivity: true }, { hash: '#/today' })
    expect(await screen.findByRole('link', { name: 'Все дела →' })).toHaveAttribute('href', '#/actions')
    expect(await screen.findByTestId('week-review-card')).toHaveTextContent('Итоги недели')
  })
})

describe('quick capture (quick-capture-field)', () => {
  it('inbox_capture_field: Enter stores the thought; «Отменить» takes it back', async () => {
    const { fake } = renderApp({ productivity: true }, { hash: '#/inbox' })
    const user = userEvent.setup()
    const field = await screen.findByRole('textbox', { name: 'Записать мысль…' })
    await user.type(field, 'позвонить маме в субботу{Enter}')
    await waitFor(() => expect(called(fake, 'inbox_capture')).toEqual([{ text: 'позвонить маме в субботу' }]))
    expect(field).toHaveValue('')
    expect(await screen.findByText('Записано во «Входящие»')).toBeInTheDocument()
    // the Inbox reloaded with the new item
    await waitFor(() => expect(screen.getAllByText('позвонить маме в субботу').length).toBeGreaterThan(1))
    await user.click(screen.getByRole('button', { name: 'Отменить' }))
    await waitFor(() => expect(called(fake, 'inbox_delete')).toHaveLength(1))
  })
})

describe('memory (memory-ux-p1)', () => {
  it('memory_tabs: Факты · Люди · Предложено запомнить', async () => {
    renderApp({ people: PEOPLE, facts: [{ text: 'Любит чай' }] }, { hash: '#/memory' })
    const user = userEvent.setup()
    const tabs = await screen.findAllByRole('tab')
    expect(tabs.map((x) => x.textContent)).toEqual(['Факты', 'Люди', 'Предложено запомнить (0)'])
    await user.click(screen.getByRole('tab', { name: 'Люди' }))
    await waitFor(() => expect(window.location.hash).toBe('#/people'))
    expect(await screen.findAllByTestId('person-row')).not.toHaveLength(0)
    await user.click(screen.getByRole('tab', { name: /Предложено запомнить/ }))
    await waitFor(() => expect(window.location.hash).toBe('#/memory/proposed'))
  })
})

describe('people (people-ux-p1)', () => {
  it('prepare_for_meeting: lists by code, the summary by the model', async () => {
    const { fake } = renderApp({ people: PEOPLE }, { hash: '#/people/p-anna' })
    const user = userEvent.setup()
    await screen.findByRole('heading', { name: /Анна Смирнова/, level: 1 })
    await user.click(screen.getByRole('button', { name: 'Подготовиться к встрече' }))
    const prep = await screen.findByTestId('person-prep')
    expect(await within(prep).findByTestId('prep-summary')).toHaveTextContent('Анна Смирнова: сводка от модели.')
    expect(prep).toHaveTextContent('Что известно')
    expect(prep).toHaveTextContent('Чего ждём')
    expect(prep).toHaveTextContent('Что можно обсудить')
    expect(prep).toHaveTextContent('модель fake/echo')
    expect(called(fake, 'person_prepare')).toEqual([{ id: 'p-anna' }])
    await user.click(within(prep).getByRole('button', { name: 'Скрыть сводку' }))
    expect(screen.queryByTestId('person-prep')).toBeNull()
  })

  it('prepare_private_person: no model text, the note says why', async () => {
    renderApp({ people: PEOPLE }, { hash: '#/people/p-ivan' })
    const user = userEvent.setup()
    await screen.findByRole('heading', { name: /Иван Петров/, level: 1 })
    await user.click(screen.getByRole('button', { name: 'Подготовиться к встрече' }))
    const prep = await screen.findByTestId('person-prep')
    expect(await within(prep).findByText(/человек личный/)).toBeInTheDocument()
    expect(within(prep).queryByTestId('prep-summary')).toBeNull()
  })

  it('person_page_read_first: no forms until a button asks', async () => {
    renderApp({ people: PEOPLE }, { hash: '#/people/p-ivan' })
    await screen.findByRole('heading', { name: /Иван Петров/, level: 1 })
    expect(screen.queryByRole('form')).toBeNull()
    expect(screen.queryByRole('textbox', { name: 'Заметка о человеке' })).toBeNull()
    expect(screen.queryByRole('button', { name: /^Удалить запись/ })).toBeNull()
  })
})
