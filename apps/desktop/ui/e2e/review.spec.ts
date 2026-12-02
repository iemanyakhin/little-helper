// WebKit runs of the weekly review, reminders, the goal page's chart and reminder settings and
// the new Settings sections (add-tasks-weekly-review §4, add-reminders §5) against the fake app
// bridge, in both themes, with an accessibility check.
import { createRequire } from 'node:module'
import { expect, test, type Browser, type Page } from '@playwright/test'
import type { FakeOptions } from '../src/testing/fake-tauri.ts'
import { RUN } from '../src/testing/goals-fixtures.ts'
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

const DATA: FakeOptions = {
  productivity: true,
  inbox: [{ id: 'in-1', text: 'Идея: подарок Олегу на день рождения' }],
  tasks: [
    { id: 't-1', title: 'Позвонить в клинику', contexts: ['@телефон'] },
    { id: 't-2', title: 'Купить подарок', contexts: [] },
    { id: 't-3', title: 'Ответ от бухгалтера', status: 'waiting', waiting_on: 'Марина', contexts: [] },
  ],
  stalledProjects: [{ id: 'p-1', outcome: 'Ремонт кухни' }],
  goals: [RUN],
  reminders: [
    { id: 'r-1', text: 'Позвонить маме', due: '2026-12-03T10:00:00+03:00' },
    { id: 'r-2', text: 'Полить цветы', due: '2026-12-02T21:30:00+03:00', status: 'held', held_until: '2026-12-03T09:00:00+03:00' },
    { id: 'r-3', text: 'Проверить почту', due: '2026-11-30T10:00:00+03:00', status: 'delivered', delivered_at: '2026-11-30T10:00:05+03:00' },
  ],
}

async function open(browser: Browser, theme: 'light' | 'dark', hash: string) {
  const context = await browser.newContext({ bypassCSP: true, colorScheme: theme, viewport: { width: 1100, height: 800 } })
  const page = await context.newPage()
  const problems: string[] = []
  page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
  page.on('console', (m) => {
    if (m.type() === 'error') problems.push(`console: ${m.text()}`)
  })
  await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
  await withFake(page, DATA)
  await page.goto(`/${hash}`)
  await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
  return { context, page, problems }
}

for (const theme of ['light', 'dark'] as const) {
  test(`weekly review: wizard, proposals, finish (${theme})`, async ({ browser }) => {
    const { context, page, problems } = await open(browser, theme, '#/review')
    await page.getByRole('button', { name: 'Начать обзор' }).click()
    await expect(page.getByTestId('review-intro')).toBeVisible()
    await page.getByRole('button', { name: 'Шаг пройден' }).click()
    const step = page.getByTestId('review-step')
    await expect(step.getByRole('heading', { level: 2 })).toHaveText('Действия: просрочено и срок на неделе')
    await page.screenshot({ path: `test-results/review-${theme}.png`, fullPage: true })
    expect(await axe(page)).toEqual([])
    await step.getByRole('group', { name: 'Позвонить в клинику' }).getByRole('button', { name: 'Сделано' }).click()
    await expect(step.getByText('✓ принято')).toBeVisible()
    await page.getByRole('navigation', { name: 'Шаги обзора' }).getByRole('button', { name: 'Проекты без следующего действия' }).click()
    const proj = page.getByRole('group', { name: 'Ремонт кухни' })
    await proj.getByRole('textbox').fill('Позвонить Олегу')
    await proj.getByRole('button', { name: 'Задать следующее действие' }).click()
    await expect(page.getByText('✓ принято')).toBeVisible()
    await page.getByRole('navigation', { name: 'Шаги обзора' }).getByRole('button', { name: 'Цели' }).click()
    await page.getByRole('button', { name: 'Завершить обзор' }).click()
    await expect(page.getByTestId('review-done')).toContainText('закрыто 1')
    expect(await axe(page)).toEqual([])
    expect(problems).toEqual([])
    await context.close()
  })

  test(`reminders: toast, list, «Напомнить» (${theme})`, async ({ browser }) => {
    const { context, page, problems } = await open(browser, theme, '#/today')
    const section = page.getByTestId('reminders')
    await expect(section.getByTestId('reminder')).toHaveCount(2)
    await page.evaluate(() =>
      (window as unknown as { __LH_FAKE__: { emit: (n: string, p: unknown) => void } }).__LH_FAKE__.emit('reminder', {
        id: 'r-9',
        kind: 'explicit',
        text: 'Позвонить Олегу',
        due: '2026-12-02T10:00:00+03:00',
        status: 'delivered',
        late: true,
        created_at: '',
      }),
    )
    await expect(page.getByText(/Позвонить Олегу \(было на/).first()).toBeVisible()
    await page.getByRole('button', { name: 'Напомнить: Купить подарок' }).click()
    await page.getByRole('textbox', { name: 'Когда' }).fill('завтра в 10')
    await page.waitForTimeout(300) // the popover's fade-in: axe measures contrast after it
    await page.screenshot({ path: `test-results/remind-${theme}.png` })
    expect(await axe(page)).toEqual([])
    await page.getByRole('button', { name: 'Поставить' }).click()
    await expect(page.getByText('Напомню завтра, 10:00', { exact: true })).toBeVisible()
    await section.getByRole('button', { name: 'Отменить напоминание «Позвонить маме»' }).click()
    await expect(section.getByTestId('reminder')).toHaveCount(1)
    await page.screenshot({ path: `test-results/today-reminders-${theme}.png`, fullPage: true })
    expect(await axe(page)).toEqual([])
    expect(problems).toEqual([])
    await context.close()
  })

  test(`goal page: chart card and goal reminders (${theme})`, async ({ browser }) => {
    const { context, page, problems } = await open(browser, theme, '#/goals/g-run')
    await expect(page.getByTestId('progress-chart')).toContainText('3 отметки')
    const box = page.getByTestId('goal-nudges')
    await box.getByRole('combobox', { name: 'Напоминания по цели' }).selectOption('own')
    await box.getByRole('combobox', { name: 'Тон' }).selectOption('supportive')
    await page.screenshot({ path: `test-results/goal-chart-${theme}.png`, fullPage: true })
    expect(await axe(page)).toEqual([])
    await box.getByRole('button', { name: 'Сохранить' }).click()
    await expect(page.getByText('Напоминания по цели сохранены', { exact: true })).toBeVisible()
    expect(problems).toEqual([])
    await context.close()
  })

  test(`settings sections (${theme})`, async ({ browser }) => {
    const { context, page, problems } = await open(browser, theme, '#/settings')
    const sections = page.getByRole('navigation', { name: 'Разделы настроек' })
    for (const [name, shot] of [
      ['Модули', 'modules'],
      ['Цели и напоминания', 'reminders'],
      ['Telegram', 'telegram'],
      ['Память и бэкап', 'backup'],
      ['MCP', 'mcp'],
    ] as const) {
      await sections.getByRole('button', { name }).click()
      await expect(page.getByRole('heading', { level: 1 })).toContainText(name)
      if (shot === 'telegram') {
        await page.getByRole('button', { name: 'Проверить' }).click()
        await page.getByRole('button', { name: 'Привязать' }).click()
        await expect(page.getByTestId('tg-pairing')).toBeVisible()
      }
      if (shot === 'reminders') {
        await page.getByRole('group', { name: 'Тон' }).getByRole('button', { name: 'Мягкий' }).click()
        await expect(page.getByTestId('tone-example')).toContainText('Без спешки')
      }
      await page.screenshot({ path: `test-results/settings-${shot}-${theme}.png`, fullPage: true })
      expect(await axe(page), shot).toEqual([])
    }
    expect(problems).toEqual([])
    await context.close()
  })
}
