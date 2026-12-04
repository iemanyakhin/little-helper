// Spec: add-projects / desktop-projects and link-task-projects (composer picker) — every
// scenario against the fake app bridge.
import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { called, renderApp } from '@/test-utils'
import { APP, OUTCOME_Q4, OUTCOME_SITE, REPORT } from '@/testing/projects-fixtures'

const nav = () => screen.getByRole('navigation', { name: 'Little Helper' })
const ready = () => screen.findByRole('combobox', { name: 'Сообщение' })

describe('Projects screens', () => {
  it('sidebar has Проекты between the chat and Память, without the productivity module', async () => {
    renderApp({})
    await ready()
    const links = within(nav())
      .getAllByRole('link')
      .map((l) => l.textContent?.trim())
    const i = links.findIndex((l) => l?.startsWith('Проекты'))
    expect(i).toBeGreaterThan(-1)
    expect(links[i + 1]).toMatch(/^Память/)
    await userEvent.setup().click(within(nav()).getByRole('link', { name: 'Проекты' }))
    expect(await screen.findByRole('heading', { name: 'Проекты', level: 1 })).toBeInTheDocument()
  })

  it('Projects list', async () => {
    renderApp({ workspaces: [REPORT] }, { hash: '#/projects' })
    const [card] = await screen.findAllByTestId('project-card')
    expect(card).toHaveTextContent('Отчёт')
    expect(card).toHaveTextContent('/Users/me/Documents/Little Helper/Отчёт')
  })

  it('Projects list: none shows the empty state with «Новый проект»', async () => {
    renderApp({}, { hash: '#/projects' })
    expect(await screen.findByText(/Проект — это папка/)).toBeInTheDocument()
    expect(screen.queryByTestId('project-card')).toBeNull()
    expect(screen.getByRole('button', { name: 'Новый проект' })).toBeInTheDocument()
  })

  it('empty state explains what a project is', async () => {
    renderApp({}, { hash: '#/projects' })
    expect(await screen.findByText(/папка с вашими файлами, своей памятью и инструкциями для помощника в AGENTS\.md/)).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Новый проект' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Добавить папку' })).toBeInTheDocument()
  })

  it('list cards show name, template, path and last opened', async () => {
    renderApp({ workspaces: [REPORT, APP] }, { hash: '#/projects' })
    const cards = await screen.findAllByTestId('project-card')
    expect(cards).toHaveLength(2)
    expect(cards[0]).toHaveTextContent('Отчёт')
    expect(cards[0]).toHaveTextContent('Шаблон: documents')
    expect(cards[0]).toHaveTextContent('/Users/me/Documents/Little Helper/Отчёт')
    expect(cards[0]).toHaveTextContent(/открыт 1 дек/)
    expect(cards[1]).toHaveTextContent('ещё не открывался')
    await userEvent.setup().click(cards[1])
    expect(await screen.findByRole('heading', { name: 'little-helper', level: 1 })).toBeInTheDocument()
  })

  it('Project page overview', async () => {
    const { fake } = renderApp({ workspaces: [REPORT] }, { hash: '#/projects/ws-report' })
    expect(await screen.findByRole('heading', { name: 'Отчёт', level: 1 })).toBeInTheDocument()
    // «Разговоры» first (add-chat-organization), the rest under «О проекте»
    const chats = await screen.findByRole('table', { name: 'Разговоры' })
    expect(within(chats).getByRole('link', { name: 'План сводки' })).toHaveAttribute('href', '#/chat/th-report')
    await userEvent.setup().click(screen.getByRole('tab', { name: 'О проекте' }))
    const overview = screen.getByRole('region', { name: 'О проекте' })
    expect(overview).toHaveTextContent('/Users/me/Documents/Little Helper/Отчёт')
    expect(overview).toHaveTextContent('Есть изменения')
    expect(overview).toHaveTextContent('git@github.com:me/report.git')
    expect(within(screen.getByRole('region', { name: 'Память проекта' })).getByText('Цифры в отчёте — со ссылками на страницы')).toBeInTheDocument()
    const outcome = screen.getByTestId('outcome')
    expect(outcome).toHaveTextContent('Сводка Q4')
    expect(outcome).toHaveTextContent('Собрать PDF')
    expect(within(screen.getByRole('region', { name: 'Цели' })).getByText('Закрыть квартал без авралов')).toBeInTheDocument()
    await userEvent.setup().click(screen.getByRole('button', { name: 'Открыть в Finder' }))
    await waitFor(() => expect(called(fake, 'workspace_open')).toEqual([{ id: 'ws-report', target: 'finder' }]))
  })

  it('terminal and VS Code buttons send their targets; the page never sends a path', async () => {
    const { fake } = renderApp({ workspaces: [REPORT] }, { hash: '#/projects/ws-report' })
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Терминал' }))
    await user.click(screen.getByRole('button', { name: 'VS Code' }))
    await waitFor(() =>
      expect(called(fake, 'workspace_open')).toEqual([
        { id: 'ws-report', target: 'terminal' },
        { id: 'ws-report', target: 'vscode' },
      ]),
    )
  })

  it('pending post-create commands run or are dropped', async () => {
    const { fake } = renderApp({ workspaces: [APP] }, { hash: '#/projects/ws-app' })
    const user = userEvent.setup()
    const section = await screen.findByRole('region', { name: 'Команды после создания' })
    expect(section).toHaveTextContent('cargo init --vcs none')
    await user.click(within(section).getByRole('button', { name: 'Выполнить' }))
    await waitFor(() => expect(called(fake, 'workspace_post_create')).toEqual([{ id: 'ws-app', approve: true }]))
    await waitFor(() => expect(screen.queryByRole('region', { name: 'Команды после создания' })).toBeNull())
  })

  it('rename and remove from the list (files stay)', async () => {
    const { fake } = renderApp({ workspaces: [REPORT] }, { hash: '#/projects/ws-report' })
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Переименовать' }))
    const input = screen.getByRole('textbox', { name: 'Новое название' })
    await user.clear(input)
    await user.type(input, 'Отчёт 2026{Enter}')
    expect(await screen.findByRole('heading', { name: 'Отчёт 2026', level: 1 })).toBeInTheDocument()
    expect(called(fake, 'workspace_rename')).toEqual([{ id: 'ws-report', name: 'Отчёт 2026' }])

    await user.click(screen.getByRole('button', { name: 'Убрать из списка' }))
    const dialog = await screen.findByRole('dialog')
    expect(dialog).toHaveTextContent('Папка и все файлы в ней останутся на месте')
    await user.click(within(dialog).getByRole('button', { name: 'Убрать из списка' }))
    expect(await screen.findByRole('heading', { name: 'Проекты', level: 1 })).toBeInTheDocument()
    expect(called(fake, 'workspace_remove')).toEqual([{ id: 'ws-report', forgetMemory: false }])
  })

  // desktop-projects "Remove asks about the project's memory" (change project-rm-memory)
  it('remove asks whether to erase the project memory', async () => {
    const { fake } = renderApp({ workspaces: [REPORT] }, { hash: '#/projects/ws-report' })
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Убрать из списка' }))
    const dialog = await screen.findByRole('dialog')
    const sw = within(dialog).getByRole('switch', { name: 'Стереть и память проекта (1 факт)' })
    expect(sw).not.toBeChecked()
    expect(dialog).toHaveTextContent('Иначе факты останутся в «Памяти»')
    await user.click(sw)
    await user.click(within(dialog).getByRole('button', { name: 'Убрать из списка' }))
    expect(await screen.findByRole('heading', { name: 'Проекты', level: 1 })).toBeInTheDocument()
    expect(called(fake, 'workspace_remove')).toEqual([{ id: 'ws-report', forgetMemory: true }])
    expect(await screen.findByText('Память проекта стёрта: 1 факт.')).toBeInTheDocument()
  })

  it('links and unlinks an outcome', async () => {
    const { fake } = renderApp({ productivity: true, workspaces: [APP], projects: [OUTCOME_SITE] }, { hash: '#/projects/ws-app' })
    const user = userEvent.setup()
    await user.click(await screen.findByRole('tab', { name: 'О проекте' }))
    await user.click(await screen.findByRole('button', { name: 'Привязать результат' }))
    await user.selectOptions(await screen.findByRole('combobox', { name: 'Привязать результат' }), OUTCOME_SITE.id)
    await user.click(screen.getByRole('button', { name: 'Привязать' }))
    expect(await screen.findByTestId('outcome')).toHaveTextContent('Запустить сайт')
    await user.click(screen.getByRole('button', { name: 'Отвязать «Запустить сайт»' }))
    await waitFor(() => expect(screen.queryByTestId('outcome')).toBeNull())
    expect(called(fake, 'workspace_link_outcome')).toEqual([{ id: 'ws-app', projectId: 'p-site' }])
    expect(called(fake, 'workspace_unlink_outcome')).toEqual([{ id: 'ws-app', projectId: 'p-site' }])
  })

  it('Create from the dialog', async () => {
    const { fake } = renderApp({}, { hash: '#/projects' })
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Новый проект' }))
    const dialog = await screen.findByRole('dialog', { name: 'Новый проект' })
    // template cards with descriptions; the location follows the template's suggestion
    expect(await within(dialog).findByText('Документы и отчёты: черновики, источники, итог')).toBeInTheDocument()
    const location = within(dialog).getByRole('textbox', { name: 'Где создать' })
    expect(location).toHaveValue('/Users/me/Projects')
    await user.click(within(dialog).getByRole('radio', { name: /documents/ }))
    expect(location).toHaveValue('~/Documents/Little Helper')
    expect(within(dialog).getByRole('textbox', { name: 'Автор' })).toHaveValue('Я')
    await user.type(within(dialog).getByRole('textbox', { name: 'Название' }), 'Отчёт')
    expect(dialog).toHaveTextContent('Папка проекта: ~/Documents/Little Helper/Отчёт')
    await user.click(within(dialog).getByRole('button', { name: 'Создать' }))
    expect(await screen.findByRole('heading', { name: 'Отчёт', level: 1 })).toBeInTheDocument()
    const [req] = called(fake, 'workspace_create') as { request: Record<string, unknown> }[]
    expect(req.request).toMatchObject({ template: 'documents', name: 'Отчёт', location: '~/Documents/Little Helper' })
    expect(req.request).not.toHaveProperty('approve_post_create')
    expect(window.location.hash).toMatch(/^#\/projects\/ws-new-/)
  })

  it('post-create commands are shown with an unchecked «Выполнить после создания»', async () => {
    const { fake } = renderApp({}, { hash: '#/projects' })
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Новый проект' }))
    const dialog = await screen.findByRole('dialog', { name: 'Новый проект' })
    await user.click(await within(dialog).findByRole('radio', { name: /code/ }))
    expect(dialog).toHaveTextContent('cargo init --vcs none')
    const box = within(dialog).getByRole('checkbox', { name: 'Выполнить после создания' })
    expect(box).not.toBeChecked()
    await user.click(box)
    await user.type(within(dialog).getByRole('textbox', { name: 'Название' }), 'app')
    await user.click(within(dialog).getByRole('button', { name: 'Создать' }))
    await screen.findByRole('heading', { name: 'app', level: 1 })
    const [req] = called(fake, 'workspace_create') as { request: Record<string, unknown> }[]
    expect(req.request).toMatchObject({ template: 'code', approve_post_create: true })
  })

  it('Add folder shows the plan first', async () => {
    const { fake } = renderApp({}, { hash: '#/projects' })
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Добавить папку' }))
    const dialog = await screen.findByRole('dialog', { name: 'Добавить папку' })
    await user.type(within(dialog).getByRole('textbox', { name: 'Путь к папке' }), '/Users/me/Projects/site')
    await user.click(within(dialog).getByRole('button', { name: 'Показать план' }))
    const plan = await within(dialog).findByTestId('adopt-plan')
    expect(plan).toHaveTextContent('.lh/project.yaml')
    expect(plan).toHaveTextContent('Файлы проекта не меняются.')
    expect(called(fake, 'workspace_adopt')).toEqual([{ request: { path: '/Users/me/Projects/site' } }])
    expect(fake.workspaces.size).toBe(0)
    await user.click(within(dialog).getByRole('button', { name: 'Добавить' }))
    expect(await screen.findByRole('heading', { name: 'site', level: 1 })).toBeInTheDocument()
    const adopts = called(fake, 'workspace_adopt') as { request: Record<string, unknown> }[]
    expect(adopts[0].request).not.toHaveProperty('confirm')
    expect(adopts[1].request).toEqual({ path: '/Users/me/Projects/site', confirm: true })
  })
})

describe('Chat project chip (workspace-links, nav-v2)', () => {
  const openPicker = async () => {
    const user = userEvent.setup()
    await ready()
    await user.click(await screen.findByRole('button', { name: /^Проект разговора: / }))
    return { user, list: await screen.findByRole('list', { name: 'Выбрать проект' }) }
  }

  it('lists workspace projects with their outcomes first, then unlinked outcomes', async () => {
    renderApp({ productivity: true, workspaces: [REPORT], projects: [OUTCOME_Q4, OUTCOME_SITE] })
    const { list } = await openPicker()
    const projects = await within(list).findByRole('list', { name: 'Проекты' })
    expect(within(projects).getAllByRole('button').map((b) => b.textContent)).toEqual(['Отчёт', 'Сводка Q4'])
    const outcomes = within(list).getByRole('list', { name: 'Результаты' })
    expect(within(outcomes).getAllByRole('button').map((b) => b.textContent)).toEqual(['Запустить сайт'])
  })

  it('picking a workspace project moves the thread and shows the chip', async () => {
    const { fake } = renderApp({
      productivity: true,
      workspaces: [REPORT],
      projects: [OUTCOME_Q4],
      threads: [{ id: 'th1', title: 'Разговор', events: [] }],
    }, { hash: '#/chat/th1' })
    const { user, list } = await openPicker()
    await user.click(await within(list).findByRole('button', { name: 'Отчёт' }))
    await waitFor(() => expect(called(fake, 'thread_update')).toEqual([{ threadId: 'th1', change: { workspaceId: 'ws-report' } }]))
    expect(called(fake, 'set_thread_project')).toEqual([])
    expect(await screen.findByRole('button', { name: 'Проект разговора: Отчёт' })).toBeInTheDocument()
  })

  it('picking an outcome under a project links both; an unlinked outcome keeps set_thread_project', async () => {
    const { fake } = renderApp({
      productivity: true,
      workspaces: [REPORT],
      projects: [OUTCOME_Q4, OUTCOME_SITE],
      threads: [{ id: 'th1', title: 'Разговор', events: [] }],
    }, { hash: '#/chat/th1' })
    let { user, list } = await openPicker()
    await user.click(await within(list).findByRole('button', { name: 'Сводка Q4' }))
    expect(await screen.findByRole('button', { name: 'Проект разговора: Отчёт · Сводка Q4' })).toBeInTheDocument()
    expect(called(fake, 'set_thread_workspace')).toEqual([{ threadId: 'th1', workspaceId: 'ws-report' }])
    expect(called(fake, 'set_thread_project')).toEqual([{ threadId: 'th1', projectId: 'p-q4' }])
    ;({ user, list } = await openPicker())
    await user.click(await within(list).findByRole('button', { name: 'Запустить сайт' }))
    await waitFor(() => expect(called(fake, 'set_thread_project')).toHaveLength(2))
    expect(called(fake, 'set_thread_workspace')).toHaveLength(1)
  })

  it('a project picked before the first message links the new thread first', async () => {
    const { fake } = renderApp({ workspaces: [REPORT] })
    const { user, list } = await openPicker()
    await user.click(await within(list).findByRole('button', { name: 'Отчёт' }))
    await user.type(await ready(), 'что дальше?{Enter}')
    await waitFor(() => expect(called(fake, 'send_message')).toHaveLength(1))
    const order = fake.calls.map(([c]) => c).filter((c) => c === 'set_thread_workspace' || c === 'send_message')
    expect(order).toEqual(['set_thread_workspace', 'send_message'])
  })
})
