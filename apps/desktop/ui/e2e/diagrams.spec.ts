// chat-diagrams in WebKit with the real Mermaid: a chat answer with a gantt chart and a mind map
// in both themes with axe, and once under the app's CSP with a frozen Object.prototype (as
// Tauri's freezePrototype) including the PNG export.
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

// as diagram_data returns them (crates/lhd/tests/diagrams.rs)
const GANTT = [
  'gantt',
  '    title Ремонт кухни',
  '    dateFormat YYYY-MM-DD',
  '    axisFormat %d.%m',
  '    section Задачи',
  '    Выбрать плитку :done, t1, 2026-11-25, 2026-11-29',
  '    Заказать замер :crit, t2, 2026-11-27, 2026-11-28',
  '    Купить лампы :t3, 2026-12-01, 2026-12-02',
  '    Покрасить стены :active, t4, 2026-12-09, 2026-12-11',
  '    section Вехи',
  '    Цель Уютный дом :milestone, m1, 2026-12-20, 0d',
].join('\n')
const MINDMAP = ['mindmap', '  root((Уютный дом))', '    Ключевые результаты', '      Бюджет — 40%', '    Ремонт кухни', '      Покрасить стены', '      Купить лампы'].join('\n')

const DATA = {
  threads: [
    {
      id: 'th-plan',
      title: 'План ремонта',
      events: [
        { type: 'user_message', text: 'Нарисуй Гант ремонта и карту цели' },
        { type: 'turn_started', turn_id: 't1', model: 'fake/echo' },
        { type: 'assistant_message', turn_id: 't1', text: `План по датам из задач:\n\n\`\`\`mermaid\n${GANTT}\n\`\`\`\n\nКарта цели:\n\n\`\`\`mermaid\n${MINDMAP}\n\`\`\``, partial: false },
        { type: 'turn_finished', turn_id: 't1' },
      ],
    },
  ],
}

async function diagramsDrawn(page: Page) {
  const gantt = page.getByRole('img', { name: 'Диаграмма: Ремонт кухни' })
  const mind = page.getByRole('img', { name: 'Диаграмма: карта' })
  await expect(gantt.locator('svg')).toBeVisible({ timeout: 15_000 })
  await expect(mind.locator('svg')).toBeVisible({ timeout: 15_000 })
  await expect(gantt).toContainText('Покрасить стены')
  await expect(mind).toContainText('Уютный дом')
  await expect(page.getByTestId('diagram-failed')).toHaveCount(0)
}

for (const theme of ['light', 'dark'] as const) {
  test(`Gantt and mind map in both themes (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, DATA)
    await page.goto('/#/chat/th-plan')
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
    await diagramsDrawn(page)
    await expect(page.getByTestId('diagram').first()).toHaveAttribute('data-scheme', theme)
    // the diagram background is the theme's surface
    const bg = await page.getByRole('img', { name: 'Диаграмма: Ремонт кухни' }).evaluate((el) => {
      const text = el.querySelector('svg text')
      return text ? getComputedStyle(text).fill : ''
    })
    expect(bg).not.toBe('')
    await page.screenshot({ path: `test-results/diagrams-${theme}.png`, fullPage: true })
    expect(await axe(page)).toEqual([])
    // «Код» shows the source
    await page.getByRole('button', { name: 'Код' }).first().click()
    await expect(page.getByTestId('diagram-code').first()).toContainText('dateFormat YYYY-MM-DD')
    expect(await axe(page)).toEqual([])
    expect(problems).toEqual([])
    await context.close()
  })
}

test('diagrams draw under the app CSP with a frozen prototype, and export PNG', async ({ page }) => {
  const problems: string[] = []
  page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
  page.on('console', (m) => {
    if (/Content Security Policy|Refused|diagram not drawn/.test(m.text())) problems.push(`console: ${m.text()}`)
  })
  await page.addInitScript(() => {
    // Tauri's freezePrototype runs before the page's scripts, in the main frame only
    if (window === window.top) Object.freeze(Object.prototype)
  })
  await withFake(page, DATA)
  await page.goto('/#/chat/th-plan')
  await expect(page.getByTestId('diagram').or(page.getByTestId('diagram-failed')).first()).toBeVisible({ timeout: 15_000 })
  await page.waitForTimeout(500)
  expect(problems).toEqual([])
  await diagramsDrawn(page)
  await page.getByRole('button', { name: 'Скачать PNG' }).first().click()
  await expect(page.getByText('Сохранено: /Users/me/Downloads/Ремонт кухни.png')).toBeVisible()
  const saved = await page.evaluate(
    () =>
      (window as unknown as { __LH_FAKE__: { calls: [string, Record<string, unknown>][] } }).__LH_FAKE__.calls.filter(([c]) => c === 'save_export').map(([, a]) => a),
  )
  expect(saved).toHaveLength(1)
  expect(saved[0]).toMatchObject({ name: 'Ремонт кухни.png', base64: true })
  expect(String(saved[0].contents)).toMatch(/^data:image\/png;base64,iVBORw0KGgo/)
  expect(String(saved[0].contents).length).toBeGreaterThan(2000)
  await page.getByRole('button', { name: 'Скачать SVG' }).nth(1).click()
  await expect(page.getByText('Сохранено: /Users/me/Downloads/карта.svg')).toBeVisible()
  expect(problems).toEqual([])
})
