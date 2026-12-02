// office-edit «Approval card shows the office diff» in WebKit against the fake app bridge, in
// both themes, with an accessibility check (changes add-office-edit-xlsx/-docx).
import { createRequire } from 'node:module'
import { expect, test, type Page } from '@playwright/test'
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

const ARGS = {
  path: 'budget.xlsx',
  ops: [
    { op: 'set_cell', cell: 'Q4!E1', value: 'Факт Q4' },
    { op: 'set_formula', cell: 'Q4!E14', formula: '=SUM(E2:E13)' },
  ],
}
const DETAILS = [
  'office diff: /Users/me/Documents/budget.xlsx · 9 change(s)',
  'Q4!E1\t\tФакт Q4',
  'Q4!E2\t\t1240000',
  'Q4!E3\t\t318500',
  'Q4!E4\t\t95000',
  'Q4!E5\t\t120000',
  'Q4!E6\t\t40000',
  'Q4!E7\t\t15000',
  'Q4!E8\t\t9000',
  'Q4!E14\t=SUM(D2:D13)\t=SUM(E2:E13)',
].join('\n')

const DATA = {
  threads: [
    {
      id: 'th-1',
      title: 'Отчёт Q4',
      events: [
        { type: 'user_message', text: 'Добавь в budget.xlsx столбец «Факт Q4».' },
        { type: 'turn_started', turn_id: 't1', model: 'm', user_seq: 1 },
        { type: 'tool_call', turn_id: 't1', call_id: 'e1', tool: 'office_edit', args: ARGS },
        { type: 'approval_requested', turn_id: 't1', call_id: 'e1', tool: 'office_edit', args: ARGS, risk: 'write', details: DETAILS },
      ],
    },
  ],
}

for (const theme of ['light', 'dark'] as const) {
  test(`office edit approval shows the cell diff table (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme, reducedMotion: 'reduce' })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, DATA)
    await page.goto('/#/chat/th-1')
    const card = page.getByTestId('approval')
    await expect(card.getByRole('heading')).toHaveText('Изменить документ budget.xlsx')
    const table = card.getByRole('table')
    await expect(table.getByRole('columnheader')).toHaveText(['Где', 'Было', 'Стало'])
    await expect(table.getByRole('row')).toHaveCount(7)
    await expect(table.getByRole('row').nth(1)).toContainText('Q4!E1')
    await expect(table.getByRole('row').nth(1)).toContainText('Факт Q4')
    await expect(card).toContainText('Можно отменить: предыдущая версия сохранится')
    await card.getByRole('button', { name: 'Показать все 9 изменений →' }).click()
    await expect(table.getByRole('row')).toHaveCount(10)
    const total = table.getByRole('row').nth(9)
    await expect(total.locator('td.del')).toHaveText(/=SUM\(D2:D13\)/)
    await expect(total.locator('td.add')).toHaveText(/=SUM\(E2:E13\)/)
    await expect(total.locator('td.del')).toHaveCSS('text-decoration-line', 'line-through')
    await page.screenshot({ path: `test-results/office-diff-${theme}.png` })
    expect(await axe(page)).toEqual([])
    expect(problems).toEqual([])
    await context.close()
  })
}
