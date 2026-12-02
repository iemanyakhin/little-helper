// WebKit runs of the migrated screens (spec: redesign-desktop-shell) against the fake app
// bridge, on the production build served with the app's CSP; screenshots go to test-results/.
import { createRequire } from 'node:module'
import { expect, test, type Page } from '@playwright/test'
import { withFake } from './fake.ts'

const axePath = createRequire(import.meta.url).resolve('axe-core/axe.min.js')

function recordProblems(page: Page): string[] {
  const problems: string[] = []
  page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
  page.on('console', (m) => {
    if (m.type() === 'error') problems.push(`console: ${m.text()}`)
  })
  return problems
}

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

const FACTS = {
  facts: [
    { id: 'f-a', text: 'Собаку зовут Шарик', kind: 'person' },
    { id: 'f-b', text: 'Шарик любит морковку', source: { type: 'thread', thread_id: 'th-1', seq: 1 } },
  ],
  candidates: [{ id: 'c1', text: 'Любит чай', kind: 'preference', replaces: null }],
  threads: [
    {
      id: 'th-1',
      title: 'Про Шарика',
      events: [
        { type: 'user_message', text: 'Шарик любит морковку' },
        { type: 'turn_started', turn_id: 't0', model: 'fake/echo' },
        { type: 'assistant_message', turn_id: 't0', text: 'Запомню.', partial: false },
        { type: 'turn_finished', turn_id: 't0' },
      ],
    },
  ],
}

test('chat: stream, approval, used facts, stop', async ({ page }) => {
  const problems = recordProblems(page)
  await withFake(page, { ...FACTS, delay: 15 })
  await page.goto('/')
  const input = page.getByRole('combobox', { name: 'Сообщение' })
  await input.fill('Что любит Шарик? Запиши файл')
  await input.press('Enter')
  const card = page.getByTestId('approval')
  await expect(card).toHaveAttribute('data-status', 'pending')
  await expect(card.getByTestId('diff')).toContainText('notes/plan.md')
  await page.screenshot({ path: 'test-results/chat-approval.png' })
  await card.getByRole('button', { name: 'Разрешить', exact: true }).click()
  await expect(card).toHaveAttribute('data-status', 'allowed')
  await expect(page.getByText('Готово: файл записан.')).toBeVisible()
  await page.getByRole('button', { name: 'Использованы факты (2)' }).click()
  await expect(page.getByRole('button', { name: 'Собаку зовут Шарик' })).toBeVisible()
  // the new thread is in the sidebar list
  await expect(page.getByRole('heading', { level: 1, name: /Что любит Шарик\?/ })).toBeVisible()
  await page.getByRole('button', { name: 'Разговоры' }).click()
  await expect(page.getByRole('list', { name: 'Разговоры' }).getByRole('link').first()).toContainText('Что любит Шарик?')
  await page.keyboard.press('Escape')

  // Stop during a slow answer
  await input.fill('Ответь медленно')
  await input.press('Enter')
  await expect(page.getByRole('button', { name: 'Стоп' })).toBeVisible()
  await expect(page.getByRole('log')).toContainText('длинный')
  await page.getByRole('button', { name: 'Стоп' }).click()
  await expect(page.getByTestId('turn-stopped')).toBeVisible()
  await page.screenshot({ path: 'test-results/chat-stopped.png' })
  expect(problems).toEqual([])
})

test('memory: accept a proposal, history, source link', async ({ page }) => {
  const problems = recordProblems(page)
  await withFake(page, FACTS)
  await page.goto('/#/memory')
  await expect(page.getByRole('heading', { level: 1, name: 'Память' })).toBeVisible()
  await page.screenshot({ path: 'test-results/memory.png' })
  await page.getByRole('tab', { name: 'Предложено (1)' }).click()
  await page.getByRole('button', { name: 'Запомнить' }).click()
  await expect(page.getByRole('tab', { name: 'Предложено (0)' })).toBeVisible()
  await page.getByRole('tab', { name: 'Факты' }).click()
  await expect(page.getByText('Любит чай', { exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'из разговора' }).click()
  await expect(page).toHaveURL(/#\/chat\/th-1\/1$/)
  await expect(page.locator('[data-highlight]')).toContainText('Шарик любит морковку')
  expect(problems).toEqual([])
})

test('settings: the productivity module switch', async ({ page }) => {
  const problems = recordProblems(page)
  await withFake(page)
  await page.goto('/#/settings')
  await page.getByRole('button', { name: 'Модули' }).click()
  const sw = page.getByRole('switch', { name: 'Продуктивность и цели', exact: true })
  await expect(sw).toHaveAttribute('aria-checked', 'false')
  await sw.click()
  await expect(sw).toHaveAttribute('aria-checked', 'true')
  await expect(page.getByRole('switch', { name: 'Продуктивность и цели: Цели' })).toBeEnabled()
  // the module's screens join the sidebar
  await expect(page.getByRole('navigation', { name: 'Little Helper' }).getByRole('link', { name: 'Входящие' })).toBeVisible()
  await page.screenshot({ path: 'test-results/settings.png', fullPage: true })
  expect(problems).toEqual([])
})

test('quick ask window', async ({ page }) => {
  const problems = recordProblems(page)
  await page.setViewportSize({ width: 560, height: 360 })
  await withFake(page)
  await page.goto('/quick.html')
  const input = page.getByRole('textbox', { name: 'Быстрый вопрос' })
  await input.fill('Сколько будет 2+2?')
  await input.press('Enter')
  await expect(page.getByTestId('quick-answer')).toHaveText('Ответ: Сколько будет 2+2?')
  await expect(page.getByRole('button', { name: 'Открыть в главном окне' })).toBeVisible()
  await page.screenshot({ path: 'test-results/quick.png' })
  expect(problems).toEqual([])
})

for (const theme of ['light', 'dark'] as const) {
  test(`screens pass an accessibility check (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme })
    const page = await context.newPage()
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, { ...FACTS, threads: [{ ...FACTS.threads[0], events: [...FACTS.threads[0].events, { type: 'user_message', text: 'Запиши файл' }, { type: 'turn_started', turn_id: 't1', model: 'm' }, { type: 'tool_call', turn_id: 't1', call_id: 'c', tool: 'fs_write', args: { path: 'a.md' } }, { type: 'approval_requested', turn_id: 't1', call_id: 'c', tool: 'fs_write', args: { path: 'a.md' }, risk: 'write', details: '--- a/a.md\n+++ b/a.md\n@@ -1 +1 @@\n-x\n+y\n' }] }] })
    for (const hash of ['#/chat/th-1', '#/memory', '#/settings']) {
      await page.goto(`/${hash}`)
      await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
      await expect(page.getByRole('navigation', { name: 'Little Helper' })).toBeVisible()
      if (hash === '#/chat/th-1') await expect(page.getByTestId('approval')).toBeVisible()
      if (hash === '#/settings') await expect(page.getByRole('group', { name: 'Режим интерфейса' })).toBeVisible()
      await page.screenshot({ path: `test-results/${hash.slice(2).replace('/', '-')}-${theme}.png` })
      expect(await axe(page), hash).toEqual([])
    }
    await page.goto('/quick.html')
    await expect(page.getByRole('textbox', { name: 'Быстрый вопрос' })).toBeVisible()
    expect(await axe(page), 'quick').toEqual([])
    await context.close()
  })
}
