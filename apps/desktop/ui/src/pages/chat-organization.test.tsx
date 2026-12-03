// desktop-chat-organization scenarios (change add-chat-organization) against the fake app
// bridge: groups by project, pinned on top, Telegram badge, «…» actions with undo, archive,
// search, the header's project chip, «Новый чат» that inherits the project.
import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { parseRoute, href } from '@/app/route'
import type { Thread } from '@/lib/api'
import { groupThreads, modelName } from '@/lib/chat/threads'
import { called, renderApp } from '@/test-utils'
import { APP, REPORT } from '@/testing/projects-fixtures'

const THREADS = [
  { id: 'th-old', title: 'Старый план ремонта', workspace_id: 'ws-app', archived: true, events: [{ type: 'user_message', text: 'ремонт' }] },
  { id: 'th-tg', title: 'Чат в Телеграме, 2026-12-03', source: 'telegram', events: [{ type: 'user_message', text: 'что у меня завтра?' }] },
  { id: 'th-kitchen', title: 'Смета кухни', workspace_id: 'ws-report', events: [{ type: 'user_message', text: 'Сравни смету от Олега с прошлой' }] },
  { id: 'th-plan', title: 'План на неделю', pinned: true, events: [{ type: 'user_message', text: 'итоги недели' }] },
]

const list = () => screen.findByRole('complementary', { name: 'Разговоры' })
const start = (hash = '#/chat', mode: 'simple' | 'extended' = 'simple') =>
  renderApp({ workspaces: [REPORT, APP], threads: THREADS }, { hash, mode })

/** Open the «…» menu of a row in the list. */
async function rowMenu(title: string) {
  const user = userEvent.setup()
  await user.click(await within(await list()).findByRole('button', { name: `Действия с разговором «${title}»` }))
  return { user, menu: await screen.findByRole('menu') }
}

describe('chat list', () => {
  it('groups threads by project, «Без проекта» last, pinned on top, Telegram badge', async () => {
    start()
    const aside = await list()
    await within(aside).findByRole('link', { name: /Смета кухни/ })
    const sections = within(aside).getAllByRole('region').map((s) => s.getAttribute('aria-label'))
    expect(sections).toEqual(['Закреплённые', 'Отчёт', 'Без проекта'])
    expect(within(within(aside).getByRole('region', { name: 'Закреплённые' })).getByRole('link')).toHaveTextContent('План на неделю')
    const none = within(aside).getByRole('region', { name: 'Без проекта' })
    expect(within(none).getByRole('link', { name: /Чат в Телеграме/ })).toHaveTextContent('Telegram')
    // the archived thread is not in the list; the archive button counts it
    expect(within(aside).queryByText('Старый план ремонта')).toBeNull()
    expect(within(aside).getByRole('button', { name: 'Архив (1)' })).toBeInTheDocument()
  })

  it('archive view lists archived threads and «Вернуть из архива» brings one back', async () => {
    const { fake } = start('#/chat/archive')
    const aside = await list()
    const link = await within(aside).findByRole('link', { name: /Старый план ремонта/ })
    expect(link).toHaveTextContent('little-helper')
    const { user, menu } = await rowMenu('Старый план ремонта')
    await user.click(within(menu).getByRole('menuitem', { name: 'Вернуть из архива' }))
    await waitFor(() => expect(called(fake, 'thread_update')).toEqual([{ threadId: 'th-old', change: { archived: false } }]))
    expect(await screen.findByText('Вернул из архива: «Старый план ремонта»')).toBeInTheDocument()
    await user.click(within(aside).getByRole('button', { name: 'Все разговоры' }))
    expect(await within(aside).findByRole('region', { name: 'little-helper' })).toHaveTextContent('Старый план ремонта')
  })

  it('search finds words in titles and messages and shows where', async () => {
    const { fake } = start()
    const user = userEvent.setup()
    const aside = await list()
    await user.type(within(aside).getByRole('textbox', { name: 'Найти в разговорах' }), 'ОЛЕГА')
    const hit = await within(aside).findByRole('link', { name: /Смета кухни/ })
    expect(hit).toHaveTextContent('Сравни смету от Олега с прошлой')
    expect(within(aside).queryByText('План на неделю')).toBeNull()
    expect(called(fake, 'threads_query')).toContainEqual({ query: { q: 'ОЛЕГА' } })
    await user.clear(within(aside).getByRole('textbox', { name: 'Найти в разговорах' }))
    await user.type(within(aside).getByRole('textbox', { name: 'Найти в разговорах' }), 'ничего такого')
    expect(await within(aside).findByText('По «ничего такого» разговоров нет. Ищу в названиях и тексте.')).toBeInTheDocument()
  })

  it('the project filter is in Extended mode only', async () => {
    start('#/chat', 'simple')
    await list()
    expect(screen.queryByRole('combobox', { name: 'Фильтр по проекту' })).toBeNull()
  })

  it('Extended: the filter shows one project', async () => {
    start('#/chat', 'extended')
    const user = userEvent.setup()
    const aside = await list()
    await user.selectOptions(await within(aside).findByRole('combobox', { name: 'Фильтр по проекту' }), 'ws-report')
    await waitFor(() => expect(within(aside).queryByText('План на неделю')).toBeNull())
    expect(within(aside).getByRole('link', { name: /Смета кухни/ })).toBeInTheDocument()
  })
})

describe('«…» menu', () => {
  it('rename in place, with undo', async () => {
    const { fake } = start()
    const { user, menu } = await rowMenu('Смета кухни')
    await user.click(within(menu).getByRole('menuitem', { name: 'Переименовать' }))
    const input = await screen.findByRole('textbox', { name: 'Новое название разговора' })
    await user.clear(input)
    await user.type(input, 'Кухня: смета{Enter}')
    expect(await within(await list()).findByRole('link', { name: /Кухня: смета/ })).toBeInTheDocument()
    expect(called(fake, 'thread_update')).toEqual([{ threadId: 'th-kitchen', change: { title: 'Кухня: смета' } }])
    expect(await screen.findByText('Переименован')).toBeInTheDocument()
  })

  it('pin moves the thread to «Закреплённые»', async () => {
    const { fake } = start()
    const { user, menu } = await rowMenu('Смета кухни')
    await user.click(within(menu).getByRole('menuitem', { name: 'Закрепить' }))
    const pinned = await within(await list()).findByRole('region', { name: 'Закреплённые' })
    await waitFor(() => expect(pinned).toHaveTextContent('Смета кухни'))
    expect(called(fake, 'thread_update')).toEqual([{ threadId: 'th-kitchen', change: { pinned: true } }])
  })

  it('move to another project', async () => {
    const { fake } = start()
    const { user, menu } = await rowMenu('Смета кухни')
    await user.hover(within(menu).getByRole('menuitem', { name: 'Переместить в проект…' }))
    await user.keyboard('{ArrowRight}')
    const item = await screen.findByRole('menuitemradio', { name: 'little-helper' })
    expect(screen.getByRole('menuitemradio', { name: 'Отчёт' })).toHaveAttribute('aria-checked', 'true')
    item.focus()
    await user.keyboard('{Enter}')
    await waitFor(() => expect(called(fake, 'thread_update')).toEqual([{ threadId: 'th-kitchen', change: { workspaceId: 'ws-app' } }]))
    expect(await screen.findByText('Перемещён в «little-helper»')).toBeInTheDocument()
    expect(await within(await list()).findByRole('region', { name: 'little-helper' })).toHaveTextContent('Смета кухни')
  })

  it('archive takes the thread out of the list', async () => {
    const { fake } = start()
    const { user, menu } = await rowMenu('Смета кухни')
    await user.click(within(menu).getByRole('menuitem', { name: 'В архив' }))
    await waitFor(() => expect(within(screen.getByRole('complementary', { name: 'Разговоры' })).queryByText('Смета кухни')).toBeNull())
    expect(fake.threads.get('th-kitchen')?.archived_at).toBeTruthy()
    expect(await screen.findByText('В архиве: «Смета кухни»')).toBeInTheDocument()
    expect(within(await list()).getByRole('button', { name: 'Архив (2)' })).toBeInTheDocument()
  })

  it('delete shows «Удалено · Отменить», and undo restores the thread', async () => {
    const { fake } = start('#/chat/th-kitchen')
    const { user, menu } = await rowMenu('Смета кухни')
    await user.click(within(menu).getByRole('menuitem', { name: /Удалить/ }))
    await waitFor(() => expect(called(fake, 'thread_delete')).toEqual([{ threadId: 'th-kitchen' }]))
    // the open thread was deleted: the chat moves to another one
    await waitFor(() => expect(window.location.hash).not.toBe('#/chat/th-kitchen'))
    expect(within(await list()).queryByText('Смета кухни')).toBeNull()
    expect(await screen.findByText('Удалено')).toBeInTheDocument()
    // toasts of earlier tests may still be in the shared toast store: the newest is ours
    await user.click(screen.getAllByRole('button', { name: 'Отменить' }).at(-1)!)
    await waitFor(() => expect(called(fake, 'thread_restore')).toEqual([{ threadId: 'th-kitchen' }]))
    expect(await within(await list()).findByRole('link', { name: /Смета кухни/ })).toBeInTheDocument()
    await waitFor(() => expect(window.location.hash).toBe('#/chat/th-kitchen'))
  })
})

describe('chat header and new chats', () => {
  it('the project chip shows the project and changes it', async () => {
    const { fake } = start('#/chat/th-plan')
    const user = userEvent.setup()
    const chip = await screen.findByRole('button', { name: 'Проект разговора: Без проекта' })
    await user.click(chip)
    await user.click(await screen.findByRole('menuitemradio', { name: 'Отчёт' }))
    await waitFor(() => expect(called(fake, 'thread_update')).toEqual([{ threadId: 'th-plan', change: { workspaceId: 'ws-report' } }]))
    expect(await screen.findByRole('button', { name: 'Проект разговора: Отчёт' })).toBeInTheDocument()
  })

  it('header «…» renames the open thread', async () => {
    const { fake } = start('#/chat/th-plan')
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Действия с разговором' }))
    await user.click(await screen.findByRole('menuitem', { name: 'Переименовать' }))
    const input = await screen.findByRole('textbox', { name: 'Новое название разговора' })
    await user.clear(input)
    await user.type(input, 'Неделя{Enter}')
    expect(await screen.findByRole('heading', { name: 'Неделя', level: 1 })).toBeInTheDocument()
    expect(called(fake, 'thread_update')).toEqual([{ threadId: 'th-plan', change: { title: 'Неделя' } }])
  })

  it('«Новый чат» in a project thread starts the next chat in the same project', async () => {
    const { fake } = start('#/chat/th-kitchen')
    const user = userEvent.setup()
    await screen.findByRole('button', { name: 'Проект разговора: Отчёт' })
    await user.click(screen.getByRole('button', { name: 'Новый чат в том же проекте' }))
    await waitFor(() => expect(window.location.hash).toBe('#/chat/new/ws-report'))
    expect(await screen.findByRole('heading', { name: 'Новый разговор в проекте «Отчёт»' })).toBeInTheDocument()
    await user.type(await screen.findByRole('combobox', { name: 'Сообщение' }), 'план отчёта{Enter}')
    await waitFor(() => expect(called(fake, 'set_thread_workspace')).toHaveLength(1))
    expect(called(fake, 'set_thread_workspace')[0]).toMatchObject({ workspaceId: 'ws-report' })
  })

  it('a project group\u2019s «+» starts a chat in that project', async () => {
    start()
    const user = userEvent.setup()
    await user.click(await within(await list()).findByRole('button', { name: 'Новый чат: Отчёт' }))
    await waitFor(() => expect(window.location.hash).toBe('#/chat/new/ws-report'))
  })

  it('⌘N on a project page starts the chat in that project', async () => {
    start('#/projects/ws-report')
    await screen.findByRole('heading', { name: 'Отчёт', level: 1 })
    await userEvent.setup().keyboard('{Meta>}n{/Meta}')
    await waitFor(() => expect(window.location.hash).toBe('#/chat/new/ws-report'))
  })

  it('a plain «Новый чат» has no project', async () => {
    start('#/chat/th-kitchen')
    const user = userEvent.setup()
    await user.click(await within(await list()).findByRole('button', { name: 'Новый чат' }))
    await waitFor(() => expect(window.location.hash).toBe('#/chat'))
    expect(await screen.findByRole('button', { name: 'Проект разговора: Без проекта' })).toBeInTheDocument()
  })
})

describe('project page «Разговоры»', () => {
  it('lists the project\u2019s threads with time and model; «Новый чат» starts there', async () => {
    start('#/projects/ws-report')
    const table = await screen.findByRole('table', { name: 'Разговоры' })
    const rows = within(table).getAllByRole('row')
    expect(rows.map((r) => r.textContent)).toEqual(expect.arrayContaining([expect.stringContaining('Смета кухни'), expect.stringContaining('План сводки')]))
    expect(within(table).getAllByRole('columnheader').map((h) => h.textContent)).toEqual(['Разговор', 'Последнее сообщение', 'Модель', 'Действия'])
    const page = screen.getByRole('heading', { name: 'Отчёт', level: 1 }).closest('.screen') as HTMLElement
    await userEvent.setup().click(within(page).getByRole('button', { name: 'Новый чат' }))
    await waitFor(() => expect(window.location.hash).toBe('#/chat/new/ws-report'))
  })

  it('an empty project offers its first chat', async () => {
    start('#/projects/ws-app')
    expect(await screen.findByText('В проекте пока нет разговоров')).toBeInTheDocument()
  })
})

describe('helpers', () => {
  const th = (id: string, extra: Partial<Thread> = {}): Thread => ({ id, title: id, status: 'idle', created_at: '', updated_at: '', ...extra })

  it('groupThreads orders projects as given, unknown ones after, «Без проекта» last', () => {
    const g = groupThreads(
      [th('a', { workspace_id: 'w2', workspace: 'Два' }), th('b'), th('c', { workspace_id: 'w9', workspace: 'Девять' }), th('d', { pinned: true, workspace_id: 'w1' }), th('e', { workspace_id: 'w1' })],
      [
        { id: 'w1', name: 'Один' },
        { id: 'w2', name: 'Два' },
      ],
    )
    expect(g.pinned.map((t) => t.id)).toEqual(['d'])
    expect(g.groups.map((x) => [x.name, x.threads.map((t) => t.id)])).toEqual([
      ['Один', ['e']],
      ['Два', ['a']],
      ['Девять', ['c']],
      ['Без проекта', ['b']],
    ])
  })

  it('routes of new chats in a project and of the archive', () => {
    expect(parseRoute('#/chat/new/ws%201')).toEqual({ page: 'chat', newIn: 'ws 1' })
    expect(href({ page: 'chat', newIn: 'ws 1' })).toBe('#/chat/new/ws%201')
    expect(parseRoute('#/chat/archive')).toEqual({ page: 'chat', archive: true })
    expect(href({ page: 'chat', archive: true })).toBe('#/chat/archive')
  })

  it('model names for Simple mode', () => {
    expect(modelName('chatgpt/gpt-6-luna')).toBe('ChatGPT · облако')
    expect(modelName('ollama/qwen3.5:4b')).toBe('На этом Mac')
    expect(modelName('kimi/k3')).toBe('Kimi · облако')
  })
})
