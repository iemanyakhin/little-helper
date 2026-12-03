// WebKit runs of the «Люди» screens (desktop-people, add-people-v0: list, capture review,
// person page, merge and split) against the fake app bridge, in both themes, with an
// accessibility check.
import { createRequire } from 'node:module'
import { expect, test, type Page } from '@playwright/test'
import { PEOPLE, PROPOSALS } from '../src/testing/people-fixtures.ts'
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
  test(`People screens are accessible in both themes (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme, reducedMotion: 'reduce' })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, { people: PEOPLE, peopleProposals: PROPOSALS })
    await page.goto('/#/chat')
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
    // nav-v2: «Люди» is a tab of «Память»
    await page.getByRole('navigation', { name: 'Little Helper' }).getByRole('link', { name: 'Память' }).click()
    await page.getByRole('tab', { name: 'Люди' }).click()
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Память')
    await expect(page.getByTestId('person-row')).toHaveCount(4) // persons only by default (fix-acceptance-2026-12-03)
    // people-ux-p1: proposals behind a banner
    await expect(page.getByTestId('people-banner')).toBeVisible()
    await page.getByTestId('people-banner').getByRole('button', { name: 'Разобрать' }).click()
    await expect(page.getByTestId('people-proposal')).toHaveCount(1)
    await page.screenshot({ path: `test-results/people-${theme}.png`, fullPage: true })
    expect(await axe(page)).toEqual([])

    // review: choose who «Иван» is and accept
    const card = page.getByTestId('people-proposal')
    await card.getByRole('combobox', { name: 'Кто такой «Иван»' }).selectOption('p-ivan')
    await card.getByRole('button', { name: 'Принять' }).click()
    await expect(page.getByTestId('people-proposal')).toHaveCount(0)
    await expect(page.getByTestId('person-row').filter({ hasText: 'Иван Петров' })).toContainText('последний контакт вчера')

    // the add dialog is accessible
    await page.getByRole('button', { name: 'Добавить человека' }).click()
    await expect(page.getByRole('dialog')).toBeVisible()
    expect(await axe(page)).toEqual([])
    await page.getByRole('dialog').getByRole('button', { name: 'Отмена' }).click()

    // person page
    await page.getByTestId('person-row').filter({ hasText: 'Иван Петров' }).click()
    await expect(page.getByRole('heading', { level: 1 })).toContainText('Иван Петров')
    await expect(page.getByTestId('interaction')).toHaveCount(2)
    await expect(page.getByTestId('person-fact')).toHaveCount(3)
    await page.screenshot({ path: `test-results/person-${theme}.png`, fullPage: true })
    expect(await axe(page)).toEqual([])

    // the meeting brief
    await page.getByRole('button', { name: 'Подготовиться к встрече' }).click()
    await expect(page.getByTestId('person-prep')).toContainText('Что известно')
    expect(await axe(page)).toEqual([])
    await page.getByRole('button', { name: 'Скрыть сводку' }).click()

    // merge and split (the «…» menu)
    await page.getByRole('button', { name: 'Ещё' }).click()
    await expect(page.getByRole('menu')).toBeVisible()
    expect(await axe(page)).toEqual([])
    await page.getByRole('menuitem', { name: 'Объединить с…' }).click()
    await expect(page.getByRole('dialog')).toBeVisible()
    expect(await axe(page)).toEqual([])
    await page.getByRole('dialog').getByRole('button', { name: 'Объединить: Иван П.' }).click()
    await expect(page.getByTestId('merged-entity')).toHaveCount(1)
    await page.getByRole('button', { name: 'Разделить: Иван П.' }).click()
    await expect(page.getByTestId('merged-entity')).toHaveCount(0)

    // note and interaction
    await page.getByRole('button', { name: '+ Факт' }).click()
    await page.getByRole('textbox', { name: 'Заметка о человеке' }).fill('Любит горы')
    await page.getByRole('button', { name: 'Добавить заметку' }).click()
    await expect(page.getByTestId('person-fact').first()).toContainText('Любит горы')
    await page.getByRole('button', { name: 'Записать встречу или разговор' }).click()
    const form = page.getByRole('form', { name: 'Записать встречу или разговор' })
    await form.getByRole('textbox', { name: 'Когда' }).fill('сегодня')
    await form.getByRole('button', { name: 'Записать встречу или разговор' }).click()
    await expect(page.getByTestId('interaction')).toHaveCount(3)
    await expect(page.getByTestId('person-stats')).toContainText('последний контакт сегодня')
    expect(await axe(page)).toEqual([])
    expect(problems).toEqual([])
    await context.close()
  })
}
