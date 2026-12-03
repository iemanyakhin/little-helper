// WebKit smoke of the add-ui-modes screens against the fake app bridge, on the production
// build under the app CSP: every screen in both themes, axe, screenshots in test-results/.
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

const today = new Date()
const iso = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`

const DATA = {
  uiMode: 'extended' as const,
  productivity: true,
  facts: [
    { id: 'f-a', text: 'Собаку зовут Шарик', kind: 'person' },
    { id: 'f-b', text: 'Шарик любит морковку' },
  ],
  threads: [
    {
      id: 'th-1',
      title: 'План на неделю',
      events: [
        { type: 'user_message', text: 'Запиши план' },
        { type: 'turn_started', turn_id: 't1', model: 'chatgpt/gpt-6-luna', user_seq: 1 },
        { type: 'tool_call', turn_id: 't1', call_id: 'c1', tool: 'fs_write', args: { path: 'notes/plan.md' } },
        { type: 'approval_requested', turn_id: 't1', call_id: 'c1', tool: 'fs_write', args: { path: 'notes/plan.md' }, risk: 'write' },
        { type: 'approval_resolved', turn_id: 't1', call_id: 'c1', tool: 'fs_write', decision: 'allow_thread' },
        { type: 'tool_result', turn_id: 't1', call_id: 'c1', tool: 'fs_write', content: 'ok', is_error: false, duration_ms: 12 },
        { type: 'assistant_message', turn_id: 't1', text: 'Готово', partial: false },
        { type: 'turn_finished', turn_id: 't1', stop_reason: 'end_turn', usage: { input_tokens: 2310, output_tokens: 640 } },
        { type: 'user_message', text: 'И ещё' },
        { type: 'turn_started', turn_id: 't2', model: 'openrouter/mistral-nemo', user_seq: 9 },
        { type: 'turn_failed', turn_id: 't2', class: 'rate_limit', message: 'slow down' },
      ],
    },
  ],
  usage: {
    days: 30,
    from: '2026-11-02',
    to: '2026-12-01',
    models: [
      { model: 'openrouter/mistral-nemo', turns: 12, input_tokens: 48200, output_tokens: 6100, cost_usd: 0.0021 },
      { model: 'chatgpt/gpt-6-luna', turns: 5, input_tokens: 11550, output_tokens: 3200, cost_usd: null },
    ],
    per_day: [
      { date: '2026-11-28', turns: 4, input_tokens: 9000, output_tokens: 1200, cost_usd: 0.0004 },
      { date: '2026-11-30', turns: 6, input_tokens: 21000, output_tokens: 3100, cost_usd: 0.001 },
      { date: '2026-12-01', turns: 7, input_tokens: 29750, output_tokens: 5000, cost_usd: 0.0007 },
    ],
    total: { turns: 17, input_tokens: 59750, output_tokens: 9300, cost_usd: 0.0021 },
    unpriced: ['chatgpt/gpt-6-luna'],
  },
  mcpLog: [
    { time: '2026-12-01T10:05:00Z', client: 'cursor', tool: 'memory_propose', query: 'Любит чай', results: 1 },
    { time: '2026-12-01T10:00:00Z', client: 'claude', tool: 'memory_search', query: 'Шарик', results: 2 },
  ],
  inbox: [
    { id: 'i1', text: 'банк позвонить про карту', channel: 'hotkey' },
    { id: 'i2', text: 'идея для книги' },
  ],
  suggestions: {
    i1: { kind: 'action', next_action: 'Позвонить в банк про карту', context: '@телефон', reason: 'Один звонок', due: { text: 'завтра', value: iso(new Date(today.getTime() + 86_400_000)), display: 'завтра' } },
  },
  tasks: [
    { id: 'k1', title: 'Отправить отчёт Анне', contexts: ['@компьютер'], energy: 'medium', estimate_min: 30, due: { text: 'сегодня', value: iso(today), display: 'сегодня' } },
    { id: 'k2', title: 'Купить молоко', contexts: ['@город'], estimate_min: 15 },
    { id: 'k3', title: 'Ответ по договору', status: 'waiting', waiting_on: 'Олег' },
  ],
}

const SCREENS: [string, string, (p: Page) => Promise<void>][] = [
  ['today', 'Сегодня', async (p) => void (await expect(p.getByTestId('now-item')).toHaveCount(2))],
  ['inbox', 'Входящие', async (p) => void (await expect(p.getByTestId('inbox-item')).toHaveCount(2))],
  ['actions', 'Дела', async (p) => void (await expect(p.getByTestId('action')).toHaveCount(2))],
  [
    'activity',
    'Журнал работы',
    async (p) => {
      await expect(p.getByTestId('activity-row')).toHaveCount(2)
      await p.getByTestId('activity-row').nth(1).getByRole('button').click()
      await expect(p.getByTestId('trace-step').first()).toBeVisible()
    },
  ],
  ['models', 'Модели и расход', async (p) => void (await expect(p.getByRole('table', { name: 'По моделям' })).toBeVisible())],
  ['permissions', 'Разрешения', async (p) => void (await expect(p.getByTestId('grant')).toHaveCount(1))],
  ['mcp', 'Доступ других ассистентов', async (p) => void (await expect(p.getByTestId('mcp-row')).toHaveCount(2))],
  [
    'memdebug',
    'Поиск по памяти: отладка',
    async (p) => {
      await p.getByRole('textbox', { name: 'Запрос к памяти' }).fill('Шарик')
      await p.getByRole('button', { name: 'Искать' }).click()
      await expect(p.getByTestId('hit')).toHaveCount(2)
    },
  ],
]

for (const theme of ['light', 'dark'] as const) {
  test(`ui-modes screens (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    page.on('console', (m) => {
      if (m.type() === 'error') problems.push(`console: ${m.text()}`)
    })
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, DATA)
    for (const [hash, title, check] of SCREENS) {
      await page.goto(`/#/${hash}`)
      await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
      await expect(page.getByRole('heading', { level: 1, name: title })).toBeVisible()
      // Extended mode comes from the daemon settings (ui.mode)
      await expect(page.getByRole('navigation', { name: 'Little Helper' }).getByRole('link', { name: 'Система' })).toBeVisible()
      await check(page)
      await page.screenshot({ path: `test-results/modes-${hash}-${theme}.png`, fullPage: true })
      expect(await axe(page), hash).toEqual([])
    }
    expect(problems).toEqual([])
    await context.close()
  })
}

test('simple mode: no Extended section, productivity screens work', async ({ page }) => {
  await withFake(page, { ...DATA, uiMode: 'simple' })
  await page.goto('/#/inbox')
  const nav = page.getByRole('navigation', { name: 'Little Helper' })
  await expect(page.getByRole('heading', { level: 1, name: 'Входящие' })).toBeVisible()
  await expect(nav.getByRole('link', { name: 'Система' })).toHaveCount(0)
  await expect(page.getByTestId('inbox-extended')).toHaveCount(0)
  await page.getByRole('listitem', { name: 'банк позвонить про карту' }).getByRole('button', { name: 'Принять' }).click()
  await expect(page.getByTestId('inbox-item')).toHaveCount(1)
  // nav-v2: «Дела» from Today
  await nav.getByRole('link', { name: 'Сегодня' }).click()
  await page.getByRole('link', { name: 'Все дела →' }).click()
  await expect(page.getByRole('region', { name: '@телефон' })).toContainText('Позвонить в банк про карту')
  await page.screenshot({ path: 'test-results/modes-simple-actions.png' })
  // Settings → Общие: the mode control writes ui.mode and adds the section
  await nav.getByRole('link', { name: 'Настройки' }).click()
  await page.getByRole('group', { name: 'Режим интерфейса' }).getByRole('button', { name: 'Расширенный' }).click()
  await expect(nav.getByRole('link', { name: 'Система' })).toBeVisible()
  expect(await page.evaluate(() => (window as unknown as { __LH_FAKE__: { settings: { values: { ui: unknown } } } }).__LH_FAKE__.settings.values.ui)).toEqual({ mode: 'extended' })
})
