// WebKit runs of the Search screen (add-search-ui, desktop-search) against the fake app
// bridge, in both themes, with an accessibility check (scenario «Search screen is accessible
// in both themes»).
import { createRequire } from 'node:module'
import { expect, test, type Page } from '@playwright/test'
import { FILES, Q4_WORKSPACE } from '../src/testing/search-fixtures.ts'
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
  test(`Search screen is accessible in both themes (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme, reducedMotion: 'reduce' })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, { files: FILES, workspaces: [Q4_WORKSPACE] })
    await page.goto('/#/chat')
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme)

    // ⌘K → search mode
    await page.getByRole('combobox', { name: 'Сообщение' }).waitFor()
    await page.keyboard.press('Meta+k')
    await page.getByRole('dialog').getByRole('combobox').fill('итоговый бюджет')
    await page.getByRole('option', { name: /Искать «итоговый бюджет» в документах/ }).click()
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Поиск по документам')
    await expect(page.getByTestId('search-group')).toHaveCount(2)
    await expect(page.getByTestId('search-group').first()).toContainText('Лист1!A4')
    await page.screenshot({ path: `test-results/search-${theme}.png`, fullPage: true })
    expect(await axe(page)).toEqual([])

    // filters
    await page.getByRole('button', { name: 'Презентации' }).click()
    await page.getByRole('searchbox', { name: 'Что найти' }).fill('тариф')
    await expect(page.getByTestId('search-group')).toHaveCount(1)
    await expect(page.getByTestId('search-group')).toContainText('слайд 2')
    expect(await axe(page)).toEqual([])

    // Extended mode: the index panel
    await page.evaluate(() => localStorage.setItem('lh.mode', 'extended'))
    await page.reload()
    await expect(page.getByTestId('index-panel')).toContainText('Готов')
    await page.screenshot({ path: `test-results/search-extended-${theme}.png`, fullPage: true })
    expect(await axe(page)).toEqual([])
    expect(problems).toEqual([])
    await context.close()
  })
}
