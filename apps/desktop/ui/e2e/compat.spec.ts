// WebKit runs of the outdated-service hint (add-api-compat-check, desktop-app "Outdated
// service") against the fake app bridge, in both themes, with an accessibility check.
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


for (const theme of ['light', 'dark'] as const) {
  test(`Outdated service banner with «Обновить службу» is accessible in both themes (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, { productivity: true, missing: ['workspaces', 'goals', 'reviews', 'reminders', 'composer', 'telegram_chat'] })
    await page.goto('/#/projects')
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
    await expect(page.getByTestId('outdated-banner')).toContainText('Доступно обновление службы')
    await expect(page.getByTestId('outdated-notice').getByRole('button', { name: 'Обновить службу' })).toBeVisible()
    await expect(page.getByText(/unknown route/)).toHaveCount(0)
    await page.screenshot({ path: `test-results/outdated-${theme}.png` })
    expect(await axe(page)).toEqual([])

    // the chat still works; the banner stays one
    await page.goto('/#/chat')
    await expect(page.getByRole('combobox', { name: 'Сообщение' })).toBeVisible()
    await expect(page.getByTestId('outdated-banner')).toHaveCount(1)
    expect(await axe(page)).toEqual([])

    // «Обновить службу»: the explanation first, then the steps, then the banner is gone
    await page.getByTestId('outdated-banner').getByRole('button', { name: 'Обновить службу' }).click()
    const before = page.getByRole('dialog', { name: 'Перед обновлением' })
    await expect(before).toContainText('Разрешать всегда')
    await page.screenshot({ path: `test-results/update-before-${theme}.png` })
    expect(await axe(page)).toEqual([])
    await before.getByRole('button', { name: 'Продолжить' }).click()
    await expect(page.getByRole('dialog', { name: /Служба обновлена до/ })).toBeVisible()
    expect(await axe(page)).toEqual([])
    await page.getByRole('button', { name: 'Готово' }).click()
    await expect(page.getByTestId('outdated-banner')).toHaveCount(0)
    expect(problems).toEqual([])
    await context.close()
  })
}
