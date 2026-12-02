// Prototype ↔ app comparison (not part of `npm run test:e2e`): screenshots every page of
// docs/design/prototypes and the matching app route at 1440×900, DPR 1, in light and dark,
// and composes side-by-side PNGs into test-results/compare/. Run: `npm run compare`.
// The prototype's viewer toolbar is hidden and its window fills the viewport, so both sides
// show the same app window.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import http from 'node:http'
import path from 'node:path'
import { test, type Browser, type Page } from '@playwright/test'
import { installFakeTauri, type FakeOptions } from '../src/testing/fake-tauri.ts'
import { BRIEF, DATA } from './data.ts'
import { ENGLISH, PROPOSAL, READING, RUN } from '../src/testing/goals-fixtures.ts'

const GOALS = [RUN, ENGLISH, READING]
const REMINDERS: FakeOptions['reminders'] = [
  { id: 'r-1', text: 'Позвонить в клинику', due: '2026-12-03T10:00:00+03:00' },
  { id: 'r-2', text: 'Тренировка: интервалы', due: '2026-12-03T18:00:00+03:00', kind: 'action' },
]

const PROTO_DIR = path.resolve(import.meta.dirname, '../../../../docs/design/prototypes')
const OUT = path.resolve(import.meta.dirname, '../test-results/compare')
const PROTO_PORT = 5304
const VIEW = { width: 1440, height: 900 }

type Mode = 'simple' | 'extended'
/** [name, prototype page, app hash route, mode, extra step on the app page, extra fake data, step on the prototype] */
const PAIRS: [string, string, string, Mode, ((p: Page) => Promise<void>)?, FakeOptions?, ((p: Page) => Promise<void>)?][] = [
  ['today', 'today', '#/today', 'simple'],
  ['today-ext', 'today', '#/today', 'extended'],
  // the prototype has no brief block (its agent line plays that role): the app with one
  ['today-brief', 'today', '#/today', 'simple', undefined, { brief: BRIEF }],
  ['inbox', 'inbox', '#/inbox', 'simple'],
  ['actions', 'next', '#/actions', 'simple'],
  // add-goals: the prototype's goals with progress, and the goal page with a pending analysis
  ['goals', 'goals', '#/goals', 'simple', undefined, { goals: GOALS, proposal: PROPOSAL }],
  [
    'goal',
    'goal',
    '#/goals/g-run',
    'simple',
    async (p) => {
      await p.getByRole('button', { name: 'Разобрать цель' }).click()
      await p.getByTestId('proposal').waitFor()
    },
    { goals: GOALS, proposal: PROPOSAL },
  ],
  ['chat', 'chat', '#/chat/th-q4', 'simple'],
  ['chat-ext', 'chat', '#/chat/th-q4', 'extended'],
  // composer-context: the prototype has no `@` picker or project chip yet; the app with the
  // picker open over the thread linked to a project
  [
    'chat-composer',
    'chat',
    '#/chat/th-q4',
    'simple',
    async (p) => {
      await p.getByRole('combobox', { name: 'Сообщение' }).pressSequentially('Подготовь к встрече @отч')
      await p.getByRole('listbox', { name: 'Подсказки' }).waitFor()
      await p.waitForTimeout(200)
    },
    {
      projects: [{ id: 'p-q4', outcome: 'Сдать отчёт Q4' }],
      threads: DATA.threads?.map((t) => (t.id === 'th-q4' ? { ...t, project_id: 'p-q4' } : t)),
    },
  ],
  ['memory', 'memory', '#/memory', 'simple'],
  ['settings', 'settings', '#/settings', 'simple'],
  // add-reminders 5.4 / weekly review 4.3: the settings sections of the prototype
  ...(
    [
      ['settings-modules', 'Модули'],
      ['settings-reminders', 'Цели и напоминания'],
      ['settings-backup', 'Память и бэкап'],
      ['settings-mcp', 'MCP'],
    ] as const
  ).map(
    ([name, section]) =>
      [
        name,
        'settings',
        '#/settings',
        'simple',
        async (p: Page) => {
          await p.getByRole('navigation', { name: 'Разделы настроек' }).getByRole('button', { name: section }).click()
          await p.waitForTimeout(300)
        },
        { reminders: REMINDERS },
        async (p: Page) => {
          await p.getByRole('navigation', { name: 'Разделы настроек' }).getByRole('button', { name: section }).click()
          await p.waitForTimeout(150)
        },
      ] as (typeof PAIRS)[number],
  ),
  // add-tasks-weekly-review 4.1: the prototype has no review screen; the app against Today
  [
    'review',
    'today',
    '#/review',
    'simple',
    async (p) => {
      await p.getByRole('button', { name: 'Начать обзор' }).click()
      await p.getByRole('button', { name: 'Шаг пройден' }).click()
      await p.waitForTimeout(300)
    },
  ],
  // add-reminders 5.2: Today with upcoming reminders
  ['today-reminders', 'today', '#/today', 'simple', undefined, { reminders: REMINDERS }],
  ['activity', 'activity', '#/activity', 'extended'],
  ['models', 'models', '#/models', 'extended'],
  ['permissions', 'permissions', '#/permissions', 'extended'],
  ['mcp', 'mcplog', '#/mcp', 'extended'],
  [
    'memdebug',
    'memdebug',
    '#/memdebug',
    'extended',
    async (p) => {
      await p.getByRole('textbox', { name: 'Запрос к памяти' }).fill('отчёт Анна')
      await p.getByRole('button', { name: 'Искать' }).click()
      await p.waitForTimeout(300)
    },
  ],
]

const HIDE_PROTO_BAR = `
  .proto-bar { display: none !important; }
  body { padding: 0 !important; }
  .window { max-width: none !important; height: 100vh !important; border: 0 !important; border-radius: 0 !important; box-shadow: none !important; }
`

let server: http.Server
test.beforeAll(async () => {
  mkdirSync(OUT, { recursive: true })
  server = http.createServer((req, res) => {
    const f = path.join(PROTO_DIR, decodeURIComponent((req.url ?? '/').split('?')[0]).replace(/^\/+/, '') || 'index.html')
    if (!f.startsWith(PROTO_DIR) || !existsSync(f)) return void res.writeHead(404).end()
    const type = f.endsWith('.css') ? 'text/css' : f.endsWith('.js') ? 'text/javascript' : 'text/html'
    res.writeHead(200, { 'content-type': `${type}; charset=utf-8` }).end(readFileSync(f))
  })
  await new Promise<void>((r) => server.listen(PROTO_PORT, r))
})
test.afterAll(() => new Promise<void>((r) => server.close(() => r())))

async function shootProto(browser: Browser, page: string, mode: Mode, theme: 'light' | 'dark', step?: (p: Page) => Promise<void>) {
  const ctx = await browser.newContext({ viewport: VIEW, deviceScaleFactor: 1, colorScheme: theme })
  const p = await ctx.newPage()
  await p.addInitScript(
    ([m, t]) => localStorage.setItem('lh-proto', JSON.stringify({ mode: m, themeChoice: t === 'dark' ? 'Тёмная' : 'Светлая', density: 'normal', prod: true })),
    [mode, theme] as const,
  )
  await p.goto(`http://localhost:${PROTO_PORT}/${page}.html`)
  await p.addStyleTag({ content: HIDE_PROTO_BAR })
  await p.waitForTimeout(150)
  if (step) await step(p)
  const buf = await p.screenshot()
  await ctx.close()
  return buf
}

async function shootApp(
  browser: Browser,
  route: string,
  mode: Mode,
  theme: 'light' | 'dark',
  step?: (p: Page) => Promise<void>,
  extra: FakeOptions = {},
) {
  const ctx = await browser.newContext({ viewport: VIEW, deviceScaleFactor: 1, colorScheme: theme, bypassCSP: true })
  const p = await ctx.newPage()
  await p.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
  await p.addInitScript(installFakeTauri, { ...DATA, ...extra, uiMode: mode })
  await p.goto(`/${route}`)
  await p.waitForTimeout(600)
  if (step) await step(p)
  const buf = await p.screenshot()
  await ctx.close()
  return buf
}

async function compose(browser: Browser, name: string, proto: Buffer, app: Buffer, size = VIEW) {
  writeFileSync(path.join(OUT, `${name}.proto.png`), proto)
  writeFileSync(path.join(OUT, `${name}.app.png`), app)
  const ctx = await browser.newContext({ viewport: { width: size.width * 2 + 24, height: size.height + 36 }, deviceScaleFactor: 1 })
  const p = await ctx.newPage()
  const img = (b: Buffer) => `data:image/png;base64,${b.toString('base64')}`
  await p.setContent(`<body style="margin:0;background:#888;font:600 16px -apple-system,sans-serif;color:#fff">
    <div style="display:flex;gap:24px"><div><div style="height:36px;line-height:36px;padding-left:8px">Прототип · ${name}</div><img src="${img(proto)}"></div>
    <div><div style="height:36px;line-height:36px;padding-left:8px">Приложение · ${name}</div><img src="${img(app)}"></div></div></body>`)
  await p.screenshot({ path: path.join(OUT, `${name}.png`) })
  await ctx.close()
}

const only = process.env.ONLY?.split(',')
const themes = (process.env.THEMES?.split(',') ?? ['light', 'dark']) as ('light' | 'dark')[]

for (const [name, proto, route, mode, step, extra, protoStep] of PAIRS) {
  if (only && !only.includes(name)) continue
  test(`compare ${name}`, async ({ browser }) => {
    for (const theme of themes) {
      const a = await shootProto(browser, proto, mode, theme, protoStep)
      const b = await shootApp(browser, route, mode, theme, step, extra)
      await compose(browser, `${name}-${theme}`, a, b)
    }
  })
}

test('compare quick', async ({ browser }) => {
  test.skip(!!only && !only.includes('quick'))
  for (const theme of themes) {
    // the quick ask is its own 560×360 window: the prototype's dialog against the window
    const pctx = await browser.newContext({ viewport: VIEW, deviceScaleFactor: 1, colorScheme: theme })
    const pp = await pctx.newPage()
    await pp.addInitScript((t) => localStorage.setItem('lh-proto', JSON.stringify({ mode: 'simple', themeChoice: t === 'dark' ? 'Тёмная' : 'Светлая', prod: true })), theme)
    await pp.goto(`http://localhost:${PROTO_PORT}/quick.html`)
    await pp.addStyleTag({ content: HIDE_PROTO_BAR })
    await pp.waitForTimeout(150)
    const a = await pp.locator('.quick').screenshot()
    await pctx.close()
    const ctx = await browser.newContext({ viewport: { width: 560, height: 360 }, deviceScaleFactor: 1, colorScheme: theme, bypassCSP: true })
    const p = await ctx.newPage()
    await p.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await p.addInitScript(installFakeTauri, DATA)
    await p.goto('/quick.html')
    await p.waitForTimeout(400)
    const b = await p.screenshot()
    await ctx.close()
    await compose(browser, `quick-${theme}`, a, b, { width: 660, height: 360 })
  }
})
