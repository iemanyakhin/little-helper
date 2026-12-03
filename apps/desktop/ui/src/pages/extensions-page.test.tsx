// Spec: desktop-extensions (add-skills-registry, add-mcp-client, add-model-routing) — the
// «Расширения» screen against the fake app bridge.
import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { called, renderApp } from '@/test-utils'
import { ROUTING, SERVERS, SKILLS } from '@/testing/extensions-fixtures'

const page = () => renderApp({ skills: SKILLS, mcpServers: SERVERS, routing: ROUTING }, { mode: 'extended', hash: '#/extensions' })

describe('Extensions screen', () => {
  it('Skills section', async () => {
    const { fake } = page()
    const user = userEvent.setup()
    expect(await screen.findByRole('heading', { name: 'Навыки и подключения', level: 1 })).toBeInTheDocument()
    const skills = await screen.findAllByTestId('skill')
    expect(skills).toHaveLength(2)
    expect(skills[0]).toHaveTextContent('weekly-review-coach')
    expect(skills[0]).toHaveTextContent('git')
    expect(skills[1]).toHaveTextContent('скрипты')
    // import from an available source
    await user.click(screen.getByRole('button', { name: 'Claude Code (1)' }))
    expect(await screen.findByText('claude-skill')).toBeInTheDocument()
    expect(called(fake, 'skills_import').at(-1)).toEqual({ request: { source: 'claude' } })
    expect(screen.queryByRole('button', { name: /^Codex/ })).not.toBeInTheDocument()
    // a typed source that is not a folder or URL
    await user.type(screen.getByRole('textbox', { name: 'Папка или git-адрес' }), 'relative')
    await user.click(screen.getByRole('button', { name: 'Добавить' }))
    expect(await screen.findByText(/is not an absolute folder/)).toBeInTheDocument()
    // remove after confirmation
    await user.click(screen.getByRole('button', { name: 'Удалить: pdf-tools' }))
    const dialog = await screen.findByRole('dialog')
    expect(dialog).toHaveTextContent('Удалить навык «pdf-tools»?')
    await user.click(within(dialog).getByRole('button', { name: 'Удалить' }))
    await waitFor(() => expect(screen.getAllByTestId('skill').map((s) => s.textContent)).not.toContain(expect.stringContaining('pdf-tools')))
    expect(called(fake, 'skill_remove').at(-1)).toEqual({ name: 'pdf-tools' })
  })

  it('MCP section', async () => {
    const { fake } = page()
    const user = userEvent.setup()
    const servers = await screen.findAllByTestId('mcp-server')
    expect(servers[0]).toHaveTextContent('подключён')
    expect(servers[0]).toHaveTextContent('инструментов: 2')
    expect(servers[1]).toHaveTextContent('ошибка')
    expect(servers[1]).toHaveTextContent('cannot start `npx`')
    expect(servers[1]).toHaveTextContent('lh secret set fs-token')
    await user.click(within(servers[0]).getByRole('button', { name: 'Инструменты' }))
    const tools = await screen.findAllByTestId('mcp-tool')
    expect(tools.map((t) => t.textContent)).toEqual([expect.stringContaining('чтение'), expect.stringContaining('внешнее')])
    // add an HTTP server
    await user.type(screen.getByRole('textbox', { name: 'Имя' }), 'notion')
    await user.type(screen.getByRole('textbox', { name: 'Команда или https-адрес' }), 'https://mcp.notion.com/mcp')
    await user.click(screen.getByRole('button', { name: 'Добавить сервер' }))
    await waitFor(() => expect(screen.getAllByTestId('mcp-server')).toHaveLength(3))
    expect(called(fake, 'mcp_server_add').at(-1)).toEqual({ request: { name: 'notion', config: { transport: 'http', url: 'https://mcp.notion.com/mcp' } } })
    // a stdio command is split into program and arguments
    await user.type(screen.getByRole('textbox', { name: 'Имя' }), 'files')
    await user.type(screen.getByRole('textbox', { name: 'Команда или https-адрес' }), 'npx -y server-fs ~/Documents')
    await user.click(screen.getByRole('button', { name: 'Добавить сервер' }))
    await waitFor(() => expect(called(fake, 'mcp_server_add').at(-1)).toEqual({ request: { name: 'files', config: { transport: 'stdio', command: 'npx', args: ['-y', 'server-fs', '~/Documents'] } } }))
    // remove
    await user.click(screen.getByRole('button', { name: 'Удалить: fs' }))
    await user.click(within(await screen.findByRole('dialog')).getByRole('button', { name: 'Удалить' }))
    await waitFor(() => expect(called(fake, 'mcp_server_remove').at(-1)).toEqual({ name: 'fs' }))
  })

  it('Routing section', async () => {
    const { fake } = page()
    const user = userEvent.setup()
    const spend = await screen.findByTestId('spend')
    expect(spend).toHaveTextContent('Лимит достигнут')
    expect(spend).toHaveTextContent('1,20 $ из 1,00 $')
    expect(screen.getByRole('table', { name: 'Классы моделей' })).toHaveTextContent('ollama/qwen3.5:4b')
    expect(screen.getByTestId('route-decision')).toHaveTextContent('вместо запрошенной')
    const daily = screen.getByRole('textbox', { name: 'Лимит в день, $' })
    await user.clear(daily)
    await user.type(daily, '2,5')
    await user.selectOptions(screen.getByRole('combobox', { name: 'Когда лимит достигнут' }), 'block')
    await user.click(screen.getByRole('button', { name: 'Сохранить' }))
    await waitFor(() =>
      expect(called(fake, 'routing_save').at(-1)).toEqual({
        policy: { classes: ROUTING.policy.classes, budget: { daily_usd: 2.5, monthly_usd: undefined, on_exceeded: 'block' } },
      }),
    )
    expect(await screen.findByText('Бюджет сохранён')).toBeInTheDocument()
    expect(await screen.findByTestId('spend')).toHaveTextContent('из 2,50 $')
  })

  it('is a tab of «Система» in the Extended sidebar', async () => {
    renderApp({}, { mode: 'extended' })
    const nav = await screen.findByRole('navigation', { name: 'Little Helper' })
    const user = userEvent.setup()
    await user.click(await within(nav).findByRole('link', { name: 'Система' }))
    await user.click(within(await screen.findByRole('navigation', { name: 'Система' })).getByRole('link', { name: 'Навыки и подключения' }))
    expect(await screen.findByRole('heading', { name: 'Навыки и подключения', level: 1 })).toBeInTheDocument()
    expect(await screen.findByText(/Навыков пока нет/)).toBeInTheDocument()
    expect(await screen.findByText('MCP-серверов нет.')).toBeInTheDocument()
  })
})
