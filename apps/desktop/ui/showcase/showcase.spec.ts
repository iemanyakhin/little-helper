// README screenshots (not part of `npm run test:e2e`): the production build against the fake
// app bridge with the made-up demo data of compare/data.ts, WebKit, 1440×900 at DPR 2.
// Run: `npm run showcase`; PNGs go to test-results/showcase/. The README's WebP files in
// docs/assets/screenshots/ are these PNGs encoded with libwebp (sharp, quality 82).
import { mkdirSync } from 'node:fs'
import path from 'node:path'
import { test, type Page } from '@playwright/test'
import { installFakeTauri, type FakeOptions } from '../src/testing/fake-tauri.ts'
import { BRIEF, DATA } from '../compare/data.ts'
import { ENGLISH, PROPOSAL, READING, RUN } from '../src/testing/goals-fixtures.ts'
import { FILES, Q4_WORKSPACE } from '../src/testing/search-fixtures.ts'
import { APP, OUTCOME_Q4, OUTCOME_SITE, REPORT } from '../src/testing/projects-fixtures.ts'
import { ROUTING, SERVERS, SKILLS } from '../src/testing/extensions-fixtures.ts'

const OUT = path.resolve(import.meta.dirname, '../test-results/showcase')
const VIEW = { width: 1440, height: 900 }
// The page clock in this machine's zone, as compare/data.ts builds event times.
const TZ = Intl.DateTimeFormat().resolvedOptions().timeZone

/** Today at `h`:`m` local time with its offset, as the daemon writes reminder times. */
const todayAt = (h: number, m = 0) => {
  const d = new Date(new Date().setHours(h, m, 0, 0))
  const p2 = (k: number) => String(k).padStart(2, '0')
  const off = -d.getTimezoneOffset()
  const sign = off >= 0 ? '+' : '-'
  return `${d.getFullYear()}-${p2(d.getMonth() + 1)}-${p2(d.getDate())}T${p2(h)}:${p2(m)}:00${sign}${p2(Math.floor(Math.abs(off) / 60))}:${p2(Math.abs(off) % 60)}`
}
const REMINDERS: FakeOptions['reminders'] = [
  { id: 'r-1', text: 'Позвонить в клинику', due: todayAt(12, 30) },
  { id: 'r-2', text: 'Тренировка: интервалы', due: todayAt(18), kind: 'action' },
]

// One capture split into two actions (add-clarify-split), first in the list.
const SPLIT_INBOX: FakeOptions = {
  inbox: [
    {
      id: 's',
      text: 'купить батарейки для датчиков дыма до пятницы, позвонить Олегу насчёт сметы после обеда',
      channel: 'telegram',
      created_at: new Date(Date.now() - 20 * 60_000).toISOString(),
    },
    ...(DATA.inbox ?? []),
  ],
  suggestions: {
    s: {
      kind: 'action',
      next_action: 'Купить батарейки для датчиков дыма',
      context: '@город',
      due: { text: 'до пятницы', value: '2026-12-04', display: 'пт, 18:00' },
      model: 'chatgpt/gpt-6-luna',
      parts: [
        {
          text: 'купить батарейки для датчиков дыма до пятницы',
          kind: 'action',
          next_action: 'Купить батарейки для датчиков дыма',
          context: '@город',
          estimate_min: 15,
          due: { text: 'до пятницы', value: '2026-12-04', display: 'пт, 18:00' },
        },
        {
          text: 'позвонить Олегу насчёт сметы после обеда',
          kind: 'action',
          next_action: 'Позвонить Олегу насчёт сметы',
          context: '@телефон',
          estimate_min: 10,
          due: { text: 'после обеда', value: '2026-12-03', display: 'сегодня, 14:00' },
        },
      ],
    },
    ...(DATA.suggestions ?? {}),
  },
}

type Shot = [name: string, route: string, extra: FakeOptions, step?: (p: Page) => Promise<void>, mode?: 'simple' | 'extended']

const SHOTS: Shot[] = [
  ['today', '#/today', { brief: BRIEF, reminders: REMINDERS }],
  ['inbox-split', '#/inbox', SPLIT_INBOX],
  [
    'chat-approval',
    '#/chat/th-q4',
    {},
    async (p) => {
      await p.getByTestId('approval').waitFor()
      await p.getByRole('button', { name: /Использованы факты/ }).first().click()
      await p.waitForTimeout(300)
    },
  ],
  ['goals', '#/goals', { goals: [RUN, ENGLISH, READING], proposal: PROPOSAL }],
  [
    'search',
    '#/search/' + encodeURIComponent('итоговый бюджет'),
    { files: FILES, workspaces: [Q4_WORKSPACE] },
    async (p) => {
      await p.getByTestId('search-group').first().waitFor()
    },
  ],
  ['projects', '#/projects', { workspaces: [REPORT, APP], projects: [OUTCOME_Q4, OUTCOME_SITE] }],
  [
    'extensions',
    '#/extensions',
    { skills: SKILLS, mcpServers: SERVERS, routing: ROUTING },
    async (p) => {
      await p.getByTestId('skill').first().waitFor()
    },
    'extended',
  ],
]

async function shoot(page: Page, theme: 'light' | 'dark', [name, route, extra, step, mode]: Shot) {
  await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
  await page.addInitScript(installFakeTauri, { ...DATA, defaultModel: 'chatgpt/gpt-6-luna', ...extra, uiMode: mode ?? 'simple' })
  await page.goto(`/${route}`)
  await page.waitForTimeout(700)
  if (step) await step(page)
  await page.waitForTimeout(200)
  await page.screenshot({ path: path.join(OUT, `${name}-${theme}.png`) })
}

const only = process.env.ONLY?.split(',')
const DARK = new Set(['chat-approval'])

mkdirSync(OUT, { recursive: true })
for (const shot of SHOTS) {
  if (only && !only.includes(shot[0])) continue
  for (const theme of ['light', 'dark'] as const) {
    if (theme === 'dark' && !DARK.has(shot[0])) continue
    test(`showcase ${shot[0]} ${theme}`, async ({ browser }) => {
      const ctx = await browser.newContext({ viewport: VIEW, deviceScaleFactor: 2, colorScheme: theme, bypassCSP: true, reducedMotion: 'reduce', timezoneId: TZ })
      await shoot(await ctx.newPage(), theme, shot)
      await ctx.close()
    })
  }
}
