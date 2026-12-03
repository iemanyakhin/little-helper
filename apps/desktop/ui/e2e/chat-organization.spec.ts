// WebKit runs of chat organization (change add-chat-organization) against the fake app bridge,
// in both themes, with axe: the list grouped by project, «…» actions with «Удалено · Отменить»,
// the archive, search, the header's project chip, the project page «Разговоры».
import { createRequire } from 'node:module'
import { expect, test, type Page } from '@playwright/test'
import { APP, REPORT } from '../src/testing/projects-fixtures.ts'
import { withFake } from './fake.ts'

const axePath = createRequire(import.meta.url).resolve('axe-core/axe.min.js')

async function axe(page: Page): Promise<string[]> {
  await page.addScriptTag({ path: axePath })
  return page.evaluate(async () => {
    const a = (window as unknown as { axe: { run: (ctx: Document, o: object) => Promise<{ violations: { id: string; impact: string; nodes: { target: string[] }[] }[] }> } }).axe
    const r = await a.run(document, { runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21aa', 'wcag22aa'] } })
    return r.violations
      .filter((v) => v.impact === 'serious' || v.impact === 'critical')
      .map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`)
  })
}

const DATA = {
  workspaces: [REPORT, APP],
  threads: [
    { id: 'th-old', title: 'Старый план ремонта', workspace_id: 'ws-app', archived: true, events: [{ type: 'user_message', text: 'ремонт' }] },
    { id: 'th-tg', title: 'Чат в Телеграме, 2026-12-03', source: 'telegram', events: [{ type: 'user_message', text: 'что у меня завтра?' }] },
    {
      id: 'th-kitchen',
      title: 'Смета кухни',
      workspace_id: 'ws-report',
      model: 'fake/echo',
      events: [
        { type: 'user_message', text: 'Сравни смету от Олега с прошлой' },
        { type: 'turn_started', turn_id: 't1', model: 'fake/echo' },
        { type: 'assistant_message', turn_id: 't1', text: 'Новая смета дороже на 12%.', partial: false },
        { type: 'turn_finished', turn_id: 't1' },
      ],
    },
    { id: 'th-plan', title: 'План на неделю', pinned: true, events: [{ type: 'user_message', text: 'итоги недели' }] },
  ],
}

for (const theme of ['light', 'dark'] as const) {
  test(`chat organization works and is accessible (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, DATA)
    await page.goto('/#/chat/th-kitchen')
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
    const list = page.getByRole('complementary', { name: 'Разговоры' })
    await expect(list.getByRole('region', { name: 'Закреплённые' })).toContainText('План на неделю')
    await expect(list.getByRole('region', { name: 'Отчёт' })).toContainText('Смета кухни')
    await expect(list.getByRole('region', { name: 'Без проекта' })).toContainText('Telegram')
    await expect(page.getByRole('button', { name: 'Проект разговора: Отчёт' })).toBeVisible()
    await page.screenshot({ path: `test-results/chats-${theme}.png` })
    expect(await axe(page)).toEqual([])

    // «…»: the menu is keyboard- and screen-reader-friendly
    await list.getByRole('button', { name: 'Действия с разговором «Смета кухни»' }).click()
    await expect(page.getByRole('menu')).toBeVisible()
    await page.getByRole('menuitem', { name: 'Переместить в проект…' }).hover()
    await expect(page.getByRole('menuitemradio', { name: 'little-helper' })).toBeVisible()
    await page.screenshot({ path: `test-results/chats-menu-${theme}.png` })
    expect(await axe(page)).toEqual([])
    await page.getByRole('menuitemradio', { name: 'little-helper' }).click()
    await expect(list.getByRole('region', { name: 'little-helper' })).toContainText('Смета кухни')
    await expect(page.getByRole('button', { name: 'Проект разговора: little-helper' })).toBeVisible()

    // delete → «Удалено · Отменить»
    await list.getByRole('button', { name: 'Действия с разговором «План на неделю»' }).click()
    await page.getByRole('menuitem', { name: /Удалить/ }).click()
    await expect(list.getByText('План на неделю')).toHaveCount(0)
    // exact: Radix also announces the toast text in a live region (see smoke.spec.ts)
    await expect(page.getByText('Удалено', { exact: true })).toBeVisible()
    const toast = page.locator('li', { has: page.getByText('Удалено', { exact: true }) })
    await page.screenshot({ path: `test-results/chats-deleted-${theme}.png` })
    await toast.getByRole('button', { name: 'Отменить' }).click()
    await expect(list.getByRole('region', { name: 'Закреплённые' })).toContainText('План на неделю')

    // search over titles and messages
    await list.getByRole('textbox', { name: 'Найти в разговорах' }).fill('дороже')
    await expect(list.getByRole('link', { name: /Смета кухни/ })).toContainText('Новая смета дороже на 12%.')
    await list.getByRole('textbox', { name: 'Найти в разговорах' }).fill('')

    // the archive
    await list.getByRole('button', { name: 'Архив (1)' }).click()
    await expect(list.getByRole('link', { name: /Старый план ремонта/ })).toBeVisible()
    expect(await axe(page)).toEqual([])
    await list.getByRole('button', { name: 'Все разговоры' }).click()

    // the project page «Разговоры» and «Новый чат» in the project
    await page.goto('/#/projects/ws-app')
    const table = page.getByRole('table', { name: 'Разговоры' })
    await expect(table).toContainText('Смета кухни')
    await page.screenshot({ path: `test-results/project-chats-${theme}.png` })
    expect(await axe(page)).toEqual([])
    await page.keyboard.press('Meta+n')
    await expect(page).toHaveURL(/#\/chat\/new\/ws-app$/)
    await expect(page.getByRole('heading', { name: 'Новый разговор в проекте «little-helper»' })).toBeVisible()
    await expect(page.getByRole('button', { name: 'Проект разговора: little-helper' })).toBeVisible()
    expect(await axe(page)).toEqual([])
    expect(problems).toEqual([])
    await context.close()
  })
}
