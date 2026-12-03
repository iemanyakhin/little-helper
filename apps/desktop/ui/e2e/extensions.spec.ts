// WebKit runs of the «Расширения» screen (desktop-extensions: skills, MCP servers, routing and
// budget) against the fake app bridge, in both themes, with an accessibility check.
import { createRequire } from 'node:module'
import { expect, test, type Page } from '@playwright/test'
import { ROUTING, SERVERS, SKILLS } from '../src/testing/extensions-fixtures.ts'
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
  test(`Extensions screen is accessible in both themes (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme, reducedMotion: 'reduce' })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    await page.addInitScript((t) => {
      localStorage.setItem('lh.theme', t)
      localStorage.setItem('lh.mode', 'extended')
    }, theme)
    await withFake(page, { skills: SKILLS, mcpServers: SERVERS, routing: ROUTING })
    await page.goto('/#/chat')
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
    // nav-v2: a tab of «Система»
    await page.getByRole('navigation', { name: 'Little Helper' }).getByRole('link', { name: 'Система' }).click()
    await page.getByRole('navigation', { name: 'Система' }).getByRole('link', { name: 'Навыки и подключения' }).click()
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Навыки и подключения')
    await expect(page.getByTestId('skill')).toHaveCount(2)
    await expect(page.getByTestId('mcp-server')).toHaveCount(2)
    await expect(page.getByTestId('spend')).toContainText('Лимит достигнут')
    await page.screenshot({ path: `test-results/extensions-${theme}.png`, fullPage: true })
    expect(await axe(page)).toEqual([])

    // MCP tools open; a skill is imported; the remove dialog is accessible
    await page.getByTestId('mcp-server').first().getByRole('button', { name: 'Инструменты' }).click()
    await expect(page.getByTestId('mcp-tool')).toHaveCount(2)
    await page.getByRole('button', { name: 'Claude Code (1)' }).click()
    await expect(page.getByTestId('skill')).toHaveCount(3)
    expect(await axe(page)).toEqual([])
    await page.getByRole('button', { name: 'Удалить: pdf-tools' }).click()
    await expect(page.getByRole('dialog')).toContainText('pdf-tools')
    expect(await axe(page)).toEqual([])
    await page.getByRole('dialog').getByRole('button', { name: 'Удалить' }).click()
    await expect(page.getByTestId('skill')).toHaveCount(2)

    // budget
    await page.getByRole('textbox', { name: 'Лимит в день, $' }).fill('2')
    await page.getByRole('button', { name: 'Сохранить' }).click()
    await expect(page.getByTestId('spend')).toContainText('из 2,00 $')
    expect(problems).toEqual([])
    await context.close()
  })
}
