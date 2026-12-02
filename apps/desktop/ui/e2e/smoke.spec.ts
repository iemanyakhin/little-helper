// WebKit smoke test of the production build (spec: design-system).
// `vite preview` serves dist/ with the CSP from src-tauri/tauri.conf.json.
import { createRequire } from 'node:module'
import { expect, test, type Page } from '@playwright/test'
import { withFake } from './fake.ts'

const axePath = createRequire(import.meta.url).resolve('axe-core/axe.min.js')

/** Records CSP violations, uncaught errors and console errors from the first script on. */
async function recordProblems(page: Page): Promise<string[]> {
  const problems: string[] = []
  await page.exposeFunction('__lhViolation', (v: string) => problems.push(`csp: ${v}`))
  await page.addInitScript(() => {
    document.addEventListener('securitypolicyviolation', (e) =>
      (window as unknown as { __lhViolation: (v: string) => void }).__lhViolation(
        `${e.violatedDirective} ${e.blockedURI || '(inline)'}`,
      ),
    )
  })
  page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
  page.on('console', (m) => {
    if (m.type() === 'error') problems.push(`console: ${m.text()}`)
  })
  return problems
}

test('UI under the app CSP', async ({ page }) => {
  const problems = await recordProblems(page)
  await withFake(page)
  const response = await page.goto('/#/components')
  expect(response?.headers()['content-security-policy']).toContain("default-src 'self'")
  await expect(page.getByRole('heading', { level: 1, name: 'Компоненты' })).toBeVisible()

  // ⌘K with a query typed in the wrong layout
  await page.keyboard.press('Meta+k')
  const palette = page.getByRole('dialog')
  await palette.getByRole('combobox').fill('gfvznm')
  await expect(palette.getByRole('option').first()).toHaveText(/Память/)
  await page.keyboard.press('Escape')
  await expect(palette).toBeHidden()

  // Radix pieces that inject styles or lock scrolling: Select, Dialog, ScrollArea, Toast
  await page.getByTestId('theme-select').click()
  await page.getByRole('option', { name: 'Тёмная' }).click()
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
  await page.getByRole('button', { name: 'Стереть всю память…' }).click()
  await expect(page.getByRole('dialog', { name: 'Стереть всю память?' })).toBeVisible()
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: 'Показать тост' }).click()
  // exact: Radix also puts the toast text into a screen-reader announcement (role=status,
  // "Уведомления Факт сохранён…") for about a second, and a substring match then sees two elements
  await expect(page.getByText('Факт сохранён', { exact: true })).toBeVisible()

  // visible focus ring (text fields always match :focus-visible; WebKit skips buttons on Tab by default)
  await page.getByLabel('Имя').focus()
  const ring = await page.evaluate(() => {
    const s = getComputedStyle(document.activeElement!)
    return { style: s.outlineStyle, width: s.outlineWidth }
  })
  expect(ring).toEqual({ style: 'solid', width: '2px' })

  await page.waitForTimeout(100)
  expect(problems).toEqual([])
})

for (const theme of ['light', 'dark'] as const) {
  test(`gallery passes an accessibility check (${theme})`, async ({ browser }) => {
    // axe is injected as a script, which the CSP would block; this context bypasses it.
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme })
    const page = await context.newPage()
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page)
    await page.goto('/#/components')
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
    await expect(page.getByRole('heading', { level: 1, name: 'Компоненты' })).toBeVisible()
    await page.screenshot({ path: `test-results/components-${theme}.png`, fullPage: true })
    await page.addScriptTag({ path: axePath })
    const violations = await page.evaluate(async () => {
      const axe = (window as unknown as { axe: { run: (ctx: Document, o: object) => Promise<{ violations: { id: string; impact: string; nodes: { target: string[] }[] }[] }> } }).axe
      const r = await axe.run(document, { runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21aa', 'wcag22aa'] } })
      return r.violations
        .filter((v) => v.impact === 'serious' || v.impact === 'critical')
        .map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`)
    })
    expect(violations).toEqual([])
    await context.close()
  })
}

test('legacy interface reachable', async ({ page }) => {
  await withFake(page, { threads: [{ id: 'th-1', title: 'Старый разговор', events: [] }] })
  await page.goto('/')
  // ⌘K only (prototypes v1: not in the sidebar)
  await page.getByRole('button', { name: /Поиск и команды/ }).click()
  await page.getByRole('combobox').fill('старый')
  await page.getByRole('option', { name: /Старый интерфейс/ }).click()
  await expect(page).toHaveURL(/\/legacy\/index\.html$/)
  // the legacy chat works against the same app commands
  await expect(page.getByText('Старый разговор')).toBeVisible()
})
