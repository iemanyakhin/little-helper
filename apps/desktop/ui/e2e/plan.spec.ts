// plan-gantt and reflection-flows in WebKit: the «План» tab of a goal and «Куда ушло время» in
// the weekly review in both themes with axe; a real pointer drag of a bar with «Отменить».
import { createRequire } from 'node:module'
import { expect, test, type Page } from '@playwright/test'
import { withFake } from './fake.ts'
import { RUN } from '../src/testing/goals-fixtures.ts'
import { FLOWS, PLAN } from '../src/testing/plan-fixtures.ts'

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

const DATA = { productivity: true, goals: [RUN], plans: { 'goal:g-run': PLAN }, flows: FLOWS }

const calls = (page: Page, cmd: string) =>
  page.evaluate(
    (c) => (window as unknown as { __LH_FAKE__: { calls: [string, unknown][] } }).__LH_FAKE__.calls.filter(([x]) => x === c).map(([, a]) => a),
    cmd,
  )

for (const theme of ['light', 'dark'] as const) {
  test(`plan tab and flows in both themes (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, { ...DATA, uiMode: 'extended' })
    await page.goto('/#/goals/g-run')
    await page.getByRole('tab', { name: 'План' }).click()
    const chart = page.getByRole('group', { name: 'План «Пробежать полумарафон»' })
    await expect(chart.getByTestId('gantt-bar')).toHaveCount(5)
    await page.getByRole('checkbox', { name: 'Критическая цепочка' }).check()
    await page.screenshot({ path: `test-results/plan-${theme}.png`, fullPage: true })
    expect(await axe(page)).toEqual([])
    await page.getByRole('button', { name: 'Таблица', exact: true }).click()
    await expect(page.getByTestId('plan-row')).toHaveCount(5)
    expect(await axe(page)).toEqual([])
    // the goal's reflection shows its flows
    await page.getByRole('tab', { name: 'Обзор' }).click()
    await expect(page.getByRole('heading', { name: 'Куда шло время' })).toBeVisible()
    // the weekly review
    await page.goto('/#/review')
    await expect(page.getByRole('img', { name: 'Потоки за 30 ноя – 6 дек 2026' })).toBeVisible()
    await page.getByRole('checkbox', { name: 'Сравнить с прошлым' }).check()
    await expect(page.getByTestId('flows-previous')).toBeVisible()
    await page.screenshot({ path: `test-results/flows-${theme}.png`, fullPage: true })
    expect(await axe(page)).toEqual([])
    expect(problems).toEqual([])
    await context.close()
  })
}

test('dragging a bar moves start and due; «Отменить» takes it back', async ({ page }) => {
  await withFake(page, DATA)
  await page.goto('/#/goals/g-run')
  await page.getByRole('tab', { name: 'План' }).click()
  const bar = page.getByRole('button', { name: /^Записаться на забег:/ })
  const body = bar.locator('.gantt-bar-body')
  const box = (await body.boundingBox())!
  // month zoom: 16 px a day → two days right
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
  await page.mouse.down()
  await page.mouse.move(box.x + box.width / 2 + 20, box.y + box.height / 2, { steps: 3 })
  await page.mouse.move(box.x + box.width / 2 + 32, box.y + box.height / 2, { steps: 3 })
  await page.mouse.up()
  await expect.poll(() => calls(page, 'plan_task_change')).toEqual([{ id: 't-sign', change: { planned_start: '2026-12-03', due: '2026-12-12' } }])
  await expect(page.getByText('Сделано · Перенёс «Записаться на забег»', { exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'Отменить' }).click()
  await expect.poll(async () => (await calls(page, 'undo_action')).length).toBe(1)
  await expect(page.getByRole('button', { name: /^Записаться на забег: 1 дек – 10 дек/ })).toBeVisible()
})

test('plan and flows run under a frozen Object.prototype (Tauri freezePrototype)', async ({ page }) => {
  const problems: string[] = []
  page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
  await page.addInitScript(() => {
    if (window === window.top) Object.freeze(Object.prototype)
  })
  await withFake(page, DATA)
  await page.goto('/#/goals/g-run')
  await page.getByRole('tab', { name: 'План' }).click()
  await expect(page.getByTestId('gantt-bar')).toHaveCount(5)
  await page.goto('/#/review')
  await expect(page.getByRole('img', { name: 'Потоки за 30 ноя – 6 дек 2026' })).toBeVisible()
  expect(problems).toEqual([])
})
