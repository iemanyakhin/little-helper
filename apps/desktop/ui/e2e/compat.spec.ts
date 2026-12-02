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

const HINT = 'Служба устарела: обновите её — lh service update'

for (const theme of ['light', 'dark'] as const) {
  test(`Outdated service hint is accessible in both themes (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, { productivity: true, missing: ['workspaces', 'goals', 'reviews', 'reminders', 'composer', 'telegram_chat'] })
    await page.goto('/#/projects')
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
    await expect(page.getByTestId('outdated-banner')).toHaveText(new RegExp(HINT))
    await expect(page.getByTestId('outdated-notice')).toContainText('lh service update')
    await expect(page.getByText(/unknown route/)).toHaveCount(0)
    await page.screenshot({ path: `test-results/outdated-${theme}.png` })
    expect(await axe(page)).toEqual([])

    // the chat still works; the banner stays one
    await page.goto('/#/chat')
    await expect(page.getByRole('combobox', { name: 'Сообщение' })).toBeVisible()
    await expect(page.getByTestId('outdated-banner')).toHaveCount(1)
    expect(await axe(page)).toEqual([])

    // copy button
    await page.getByRole('button', { name: /Копировать команду/ }).click()
    await expect(page.getByText(/^(Скопировано|Не удалось скопировать)$/).first()).toBeVisible()
    expect(problems).toEqual([])
    await context.close()
  })
}
