// WebKit runs of the Projects screens (add-projects, desktop-projects) against the fake app
// bridge, in both themes, with an accessibility check (scenario «Projects screens are
// accessible in both themes»).
import { createRequire } from 'node:module'
import { expect, test, type Page } from '@playwright/test'
import { APP, OUTCOME_Q4, OUTCOME_SITE, REPORT } from '../src/testing/projects-fixtures.ts'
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
  test(`Projects screens are accessible in both themes (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, { productivity: true, workspaces: [REPORT, APP], projects: [OUTCOME_Q4, OUTCOME_SITE] })
    await page.goto('/#/projects')
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
    await expect(page.getByTestId('project-card')).toHaveCount(2)
    await page.screenshot({ path: `test-results/projects-${theme}.png` })
    expect(await axe(page)).toEqual([])

    await page.getByTestId('project-card').first().click()
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Отчёт')
    await expect(page.getByRole('table', { name: 'Разговоры' })).toBeVisible()
    await page.getByRole('tab', { name: 'О проекте' }).click()
    await expect(page.getByTestId('outcome')).toContainText('Собрать PDF')
    await expect(page.getByText('Есть изменения').first()).toBeVisible()
    await page.screenshot({ path: `test-results/project-${theme}.png`, fullPage: true })
    expect(await axe(page)).toEqual([])

    // a project with pending post-create commands
    await page.goto('/#/projects/ws-app')
    await expect(page.getByRole('region', { name: 'Команды после создания' })).toBeVisible()
    expect(await axe(page)).toEqual([])

    // the dialogs
    await page.goto('/#/projects')
    await page.getByRole('button', { name: 'Новый проект' }).click()
    const dialog = page.getByRole('dialog', { name: 'Новый проект' })
    await expect(dialog.getByTestId('template-card')).toHaveCount(4)
    await dialog.getByRole('radio', { name: /documents/ }).check()
    await expect(dialog.getByRole('textbox', { name: 'Где создать' })).toHaveValue('~/Documents/Little Helper')
    await page.screenshot({ path: `test-results/project-new-${theme}.png` })
    expect(await axe(page)).toEqual([])
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: 'Добавить папку' }).click()
    const adopt = page.getByRole('dialog', { name: 'Добавить папку' })
    await adopt.getByRole('textbox', { name: 'Путь к папке' }).fill('/Users/me/Projects/site')
    await adopt.getByRole('button', { name: 'Показать план' }).click()
    await expect(adopt.getByTestId('adopt-plan')).toContainText('.lh/project.yaml')
    await page.screenshot({ path: `test-results/project-adopt-${theme}.png` })
    expect(await axe(page)).toEqual([])
    expect(problems).toEqual([])
    await context.close()
  })
}
