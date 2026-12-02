// WebKit runs of the Goals screens (add-goals, desktop-goals) against the fake app bridge, in
// both themes, with an accessibility check.
import { createRequire } from 'node:module'
import { expect, test, type Page } from '@playwright/test'
import { ENGLISH, PROPOSAL, READING, RUN } from '../src/testing/goals-fixtures.ts'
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

for (const theme of ['light', 'dark'] as const) {
  test(`goals: list, goal page, check-in, analysis (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, { productivity: true, goals: [RUN, ENGLISH, READING], proposal: PROPOSAL })
    await page.goto('/#/goals')
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
    await expect(page.getByTestId('goal-card')).toHaveCount(3)
    await expect(page.getByTestId('goal-card').first()).toContainText('Отстаёт')
    await page.screenshot({ path: `test-results/goals-${theme}.png` })
    expect(await axe(page)).toEqual([])

    await page.getByTestId('goal-card').first().click()
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(RUN.title)
    await page.getByRole('textbox', { name: 'Новое значение: Длинная пробежка' }).fill('15')
    await page.getByRole('button', { name: 'Отметить' }).click()
    await expect(page.getByText('15 / 21 км')).toBeVisible()
    await page.getByRole('button', { name: 'Разобрать цель' }).click()
    await expect(page.getByTestId('proposal')).toContainText('Записаться на забег')
    await page.screenshot({ path: `test-results/goal-${theme}.png`, fullPage: true })
    expect(await axe(page)).toEqual([])
    await page.getByTestId('proposal').getByRole('button', { name: 'Принять', exact: true }).click()
    await expect(page.getByTestId('proposal')).toHaveCount(0)
    await expect(page.getByText('Тренировки в неделю')).toBeVisible()
    expect(problems).toEqual([])
    await context.close()
  })
}
