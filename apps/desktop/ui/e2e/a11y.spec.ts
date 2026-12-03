// P0-7 (docs/design/ux-research-2026-12.md §3.3): axe on every screen in WebKit, in Simple and
// Extended modes, with the ⌘K palette open (empty and with a query), on the production build.
// Only serious and critical violations fail (as in screens.spec.ts).
import { createRequire } from 'node:module'
import { expect, test, type Page } from '@playwright/test'
import { withFake } from './fake.ts'

test.use({ bypassCSP: true })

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
  people: [{ id: 'p-ivan', name: 'Иван Петров', aliases: ['Ваня'] }],
  facts: [{ id: 'f-gost', text: 'Отчёты пишу по ГОСТ' }],
  tasks: [{ id: 't-1', title: 'Позвонить Ивану про договор' }],
  threads: [{ id: 'th-1', title: 'Про отчёт', events: [{ type: 'user_message', text: 'Привет' }] }],
}

const SIMPLE = ['#/today', '#/inbox', '#/actions', '#/chat', '#/chat/th-1', '#/goals', '#/review', '#/projects', '#/memory', '#/memory/proposed', '#/people', '#/people/p-ivan', '#/search/отчёт', '#/settings']
const EXTENDED = ['#/system', '#/activity', '#/models', '#/permissions', '#/mcp', '#/extensions', '#/memdebug']

for (const mode of ['simple', 'extended'] as const) {
  test(`every screen passes axe (${mode})`, async ({ page }) => {
    await withFake(page, { ...DATA, uiMode: mode })
    const found: string[] = []
    for (const hash of mode === 'simple' ? SIMPLE : [...SIMPLE, ...EXTENDED]) {
      await page.goto(`/${hash}`)
      await expect(page.getByRole('navigation', { name: 'Little Helper' })).toBeVisible()
      await page.waitForTimeout(150)
      for (const v of await axe(page)) found.push(`${hash} ${v}`)
    }
    expect(found).toEqual([])
  })
}

test('the open ⌘K palette passes axe, empty and with results', async ({ page }) => {
  await withFake(page, DATA)
  await page.goto('/#/today')
  await expect(page.getByRole('navigation', { name: 'Little Helper' })).toBeVisible()
  await page.keyboard.press('Meta+k')
  const input = page.getByRole('combobox', { name: 'Поиск и команды' })
  await expect(input).toBeFocused()
  expect(await axe(page), 'empty').toEqual([])
  await input.fill('Иван')
  await expect(page.getByRole('group', { name: 'Люди' }).getByRole('option')).toHaveText(/Иван Петров/)
  expect(await axe(page), 'Иван').toEqual([])
  await page.keyboard.press('ArrowDown')
  const active = await input.getAttribute('aria-activedescendant')
  expect(active).toBeTruthy()
  await expect(page.locator(`[id="${active}"]`)).toHaveAttribute('aria-selected', 'true')
  await input.fill('qqqqzz')
  // the document search and «Записать: …» (quick-capture-field)
  await expect(page.getByRole('option')).toHaveCount(2)
  expect(await axe(page), 'nothing').toEqual([])
  await page.screenshot({ path: 'test-results/palette-ivan.png' })
})
