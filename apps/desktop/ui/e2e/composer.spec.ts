// composer-context in WebKit against the fake app bridge, in both themes, with an
// accessibility check while the `@` picker is open: `/` menu, tool hint, `@` chips, project.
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

const DATA = {
  productivity: true,
  projects: [{ id: 'p1', outcome: 'Запустить сайт' }],
  tasks: [{ id: 'a1', title: 'Позвонить в телефонную компанию', contexts: ['@телефон'] }],
  facts: [
    { id: 'f1', text: 'Телефон мамы в записной книжке' },
    { id: 'f2', text: 'Телефон врача', private: true },
  ],
}

for (const theme of ['light', 'dark'] as const) {
  test(`composer: commands, tool hint, context chips, project (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, DATA)
    await page.goto('/')
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
    const input = page.getByRole('combobox', { name: 'Сообщение' })
    const menu = page.getByRole('listbox', { name: 'Подсказки' })

    // `/` menu: keyboard to a tool, the hint becomes a chip
    await input.fill('/')
    await expect(menu).toBeVisible()
    await page.screenshot({ path: `test-results/composer-slash-${theme}.png` })
    await input.pressSequentially('note')
    await expect(menu.getByRole('option', { name: /note_write/ })).toHaveAttribute('aria-selected', 'true')
    await input.press('Enter')
    const chips = page.getByRole('list', { name: 'Приложено к сообщению' })
    await expect(chips).toContainText('Инструмент: Записать заметку')

    // `@` picker: groups, a locked private fact, a task chip
    await input.pressSequentially('позвони @теле')
    await expect(menu.getByRole('option', { name: /Телефон врача/ })).toHaveAttribute('aria-disabled', 'true')
    await expect(menu.getByRole('group')).toHaveCount(3)
    await page.screenshot({ path: `test-results/composer-mention-${theme}.png` })
    expect(await axe(page)).toEqual([])
    await input.press('Enter')
    await expect(chips.getByRole('listitem')).toHaveCount(2)

    // project chip, then send: the thread is linked before the message
    await page.getByRole('button', { name: 'Проект разговора: Без проекта' }).click()
    await page.getByRole('button', { name: 'Запустить сайт', exact: true }).click()
    await expect(page.getByRole('button', { name: 'Проект разговора: Запустить сайт' })).toBeVisible()
    await expect(page.getByRole('list', { name: 'Выбрать проект' })).toHaveCount(0)
    await page.screenshot({ path: `test-results/composer-chips-${theme}.png` })
    await input.press('Enter')
    await expect(page.getByRole('log')).toContainText('позвони')
    await expect(chips).toHaveCount(0)
    expect(await axe(page)).toEqual([])

    // a built-in command answers locally
    await input.fill('/capture купить молоко')
    await input.press('Escape')
    await input.press('Enter')
    await expect(page.getByTestId('local-note')).toContainText('Записано во Входящие')
    expect(problems).toEqual([])
    await context.close()
  })
}
