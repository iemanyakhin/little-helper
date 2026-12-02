// WebKit runs of Today's calendar and morning brief (redesign-desktop-shell "Today calendar"
// and "Today brief") against the fake app bridge, in both themes, with an accessibility check.
import { createRequire } from 'node:module'
import { expect, test, type Page } from '@playwright/test'
import type { FakeOptions } from '../src/testing/fake-tauri.ts'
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

const p2 = (k: number) => String(k).padStart(2, '0')
/** RFC 3339 `hours` from now, in the machine's zone with its offset (as the daemon writes). */
function fromNow(hours: number) {
  const x = new Date(Date.now() + hours * 3_600_000)
  const off = -x.getTimezoneOffset()
  const z = `${off >= 0 ? '+' : '-'}${p2(Math.floor(Math.abs(off) / 60))}:${p2(Math.abs(off) % 60)}`
  return `${x.getFullYear()}-${p2(x.getMonth() + 1)}-${p2(x.getDate())}T${p2(x.getHours())}:${p2(x.getMinutes())}:00${z}`
}
const d = new Date()
const today = `${d.getFullYear()}-${p2(d.getMonth() + 1)}-${p2(d.getDate())}`

const DAY: FakeOptions = {
  productivity: true,
  tasks: [{ id: 'k1', title: 'Отправить Анне план отчёта Q4', contexts: ['@компьютер'] }],
  calendar: {
    stale: true,
    issues: [{ account_id: 'acc-1', code: 'unavailable', message: 'CalDAV server did not answer' }],
    events: [
      { title: 'Планёрка', start: fromNow(-0.5), end: fromNow(-0.25) },
      { title: 'Обед с Олегом', start: fromNow(0.5), end: fromNow(1), location: 'Кафе «Хлеб и вино»\n  ул. Ленина, 5' },
      { title: 'Созвон с Анной', start: fromNow(0.75), end: fromNow(0.9), status: 'tentative', location: 'Zoom' },
    ],
  },
  brief: {
    text: 'Доброе утро! Сегодня три встречи: планёрка, обед с Олегом и созвон с Анной. ' + 'Начните с плана отчёта — срок сегодня. '.repeat(8),
    created_at: `${today}T08:00:00`,
    model: 'chatgpt/gpt-6-luna',
  },
}

for (const theme of ['light', 'dark'] as const) {
  test(`today: calendar and brief (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, DAY)
    await page.goto('/#/today')
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
    const cal = page.getByTestId('today-calendar')
    await expect(cal.getByTestId('calendar-event')).toHaveCount(3)
    await expect(cal.getByText('Кафе «Хлеб и вино» ул. Ленина, 5')).toBeVisible()
    await expect(cal.getByText(/^Сейчас \d\d:\d\d$/)).toBeVisible()
    await expect(cal.getByTestId('calendar-stale')).toContainText('может быть устаревшим')
    const brief = page.getByTestId('today-brief')
    await expect(brief.getByRole('button', { name: 'Показать полностью' })).toHaveAttribute('aria-expanded', 'false')
    await expect(page.getByText('Отправить Анне план отчёта Q4')).toBeVisible()
    await page.screenshot({ path: `test-results/today-calendar-${theme}.png` })
    expect(await axe(page)).toEqual([])
    await brief.getByRole('button', { name: 'Показать полностью' }).click()
    await expect(brief.getByRole('button', { name: 'Свернуть' })).toHaveAttribute('aria-expanded', 'true')
    expect(problems).toEqual([])
    await context.close()
  })
}

test('today: not connected and unreadable calendars', async ({ browser }) => {
  const context = await browser.newContext({ bypassCSP: true })
  const page = await context.newPage()
  await withFake(page, { productivity: true })
  await page.goto('/#/today')
  const cal = page.getByTestId('today-calendar')
  await expect(cal).toContainText('Календарь не подключён')
  await expect(cal.getByText('lh calendar connect eventkit')).toBeVisible()
  await expect(cal).not.toContainText('Событий нет')
  expect(await axe(page)).toEqual([])

  await withFake(page, { productivity: true, calendar: { error: 'internal' } })
  await page.reload()
  await expect(page.getByTestId('today-calendar')).toContainText('Календарь не прочитан')
  await expect(page.getByTestId('today-calendar')).not.toContainText('Событий нет')
  await context.close()
})

// desktop-shell "Live Today calendar": a daemon announcement and «Обновить» reload the block
for (const theme of ['light', 'dark'] as const) {
  test(`today: calendar refresh on event and button (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme })
    const page = await context.newPage()
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, { productivity: true, calendar: { events: [{ title: 'Планёрка', start: fromNow(1), end: fromNow(1.5) }] } })
    await page.goto('/#/today')
    const cal = page.getByTestId('today-calendar')
    await expect(cal.getByTestId('calendar-event')).toHaveCount(1)
    const count = (cmd: string) =>
      page.evaluate((c) => (window as unknown as { __LH_FAKE__: { calls: [string, unknown][] } }).__LH_FAKE__.calls.filter(([x]) => x === c).length, cmd)
    expect(await count('calendar_today')).toBe(1)
    await page.evaluate((d) => (window as unknown as { __LH_FAKE__: { emit: (n: string, p: unknown) => void } }).__LH_FAKE__.emit('calendar-changed', [d]), today)
    await expect.poll(() => count('calendar_today')).toBe(2)
    const button = cal.getByRole('button', { name: 'Обновить календарь' })
    await expect(button).toHaveText('Обновить')
    expect(await axe(page)).toEqual([])
    await button.click()
    await expect.poll(() => count('calendar_sync')).toBe(1)
    await expect(button).toBeEnabled()
    await expect(cal.getByTestId('calendar-event')).toHaveCount(1)
    await context.close()
  })
}
