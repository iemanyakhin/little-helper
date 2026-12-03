// WebKit runs of UX P1 (changes nav-v2, undoable-actions UI, quick-capture-field): the sidebar
// in both modes, «Система» tabs, «Сделано · Отменить» lines and one card per model step, the
// Inbox capture field — in both themes, with screenshots and axe.
import { createRequire } from 'node:module'
import { expect, test, type Page } from '@playwright/test'
import { REPORT } from '../src/testing/projects-fixtures.ts'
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

const LATER = '2099-01-01T00:00:00Z'
const done = (call: string, summary: string) => ({ type: 'action_done', turn_id: 't1', call_id: call, tool: 'task_add', summary, undo_id: `u-${call}`, expires_at: LATER })
const ask = (call: string, path: string) => ({ type: 'approval_requested', turn_id: 't2', call_id: call, tool: 'fs_write', args: { path }, risk: 'write', batch: { id: 'b1', size: 2 }, project: 'Отчёт' })

const DATA = {
  productivity: true,
  workspaces: [REPORT],
  threads: [
    {
      id: 'th-done',
      title: 'Встреча с Иваном',
      events: [
        { type: 'user_message', text: 'Встретил Ивана, напомни в пятницу и добавь задачу' },
        { type: 'turn_started', turn_id: 't1', model: 'fake/echo' },
        done('c1', 'Записал встречу: Иван Петров'),
        done('c2', 'Напомню в пт, 5 дек., 10:00'),
        done('c3', 'Добавил дело: Найти портфолио'),
        { type: 'assistant_message', turn_id: 't1', text: 'Готово.' },
        { type: 'turn_finished', turn_id: 't1' },
      ],
    },
    {
      id: 'th-batch',
      title: 'Отчёт Q4',
      workspace_id: 'ws-report',
      events: [
        { type: 'user_message', text: 'Обнови оба файла' },
        { type: 'turn_started', turn_id: 't2', model: 'fake/echo' },
        ask('c4', 'a.md'),
        ask('c5', 'b.md'),
      ],
    },
  ],
}

for (const theme of ['light', 'dark'] as const) {
  test(`nav v2 and undoable actions (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme, reducedMotion: 'reduce' })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, { ...DATA, uiMode: 'simple' })
    const nav = page.getByRole('navigation', { name: 'Little Helper' })

    // Simple: six items and Settings
    await page.goto('/#/today')
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
    await expect(nav.getByRole('link', { name: 'Цели' })).toBeVisible()
    await expect(nav.getByRole('link')).toHaveText([/^Сегодня/, /^Входящие/, /^Чат/, /^Проекты/, /^Цели/, /^Память/, /^Настройки/])
    await expect(page.getByTestId('week-review-card')).toBeVisible()
    await page.screenshot({ path: `test-results/nav-v2-simple-${theme}.png` })
    expect(await axe(page)).toEqual([])

    // Extended: «Система» with tabs
    await page.keyboard.press('Meta+k')
    await page.getByRole('combobox', { name: 'Поиск и команды' }).fill('расширенный')
    await page.getByRole('option', { name: /Расширенный режим/ }).click()
    await nav.getByRole('link', { name: 'Система' }).click()
    const tabs = page.getByRole('navigation', { name: 'Система' })
    await expect(tabs.getByRole('link')).toHaveCount(6)
    await tabs.getByRole('link', { name: 'Разрешения' }).click()
    await expect(page.getByRole('heading', { level: 1, name: 'Разрешения' })).toBeVisible()
    await page.screenshot({ path: `test-results/nav-v2-system-${theme}.png` })
    expect(await axe(page)).toEqual([])

    // «Сделано · Отменить»
    await page.goto('/#/chat/th-done')
    const lines = page.getByTestId('done-line')
    await expect(lines).toHaveCount(3)
    await page.screenshot({ path: `test-results/done-lines-${theme}.png` })
    expect(await axe(page)).toEqual([])
    await page.getByRole('button', { name: 'Отменить: Записал встречу: Иван Петров' }).click()
    await expect(lines.first()).toContainText('Отменено')

    // one card per model step
    await page.goto('/#/chat/th-batch')
    const card = page.getByTestId('approval-batch')
    await expect(card).toContainText('Нужно ваше решение: 2 действия')
    await page.screenshot({ path: `test-results/approval-batch-${theme}.png` })
    expect(await axe(page)).toEqual([])
    await card.getByRole('button', { name: /Разрешить все \(2\)/ }).click()
    await expect(page.getByTestId('approval')).toHaveCount(2)

    // «Записать мысль…»
    await page.goto('/#/inbox')
    await page.getByRole('textbox', { name: 'Записать мысль…' }).fill('позвонить маме')
    await page.keyboard.press('Enter')
    await expect(page.getByText('Записано во «Входящие»', { exact: true })).toBeVisible()
    expect(await axe(page)).toEqual([])
    expect(problems).toEqual([])
    await context.close()
  })
}
