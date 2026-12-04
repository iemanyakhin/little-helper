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
import { PEOPLE } from '../src/testing/people-fixtures.ts'
import { FLOWS, PLAN } from '../src/testing/plan-fixtures.ts'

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

// A conversation in the project «Отчёт» (header chip) where the agent acted without asking:
// each step is a «Сделано · Отменить» line (undoable-actions).
const LATER = '2099-01-01T00:00:00Z'
const done = (call: string, tool: string, summary: string) => ({ type: 'action_done', turn_id: 'd1', call_id: call, tool, summary, undo_id: `u-${call}`, expires_at: LATER })
const MEETING_THREAD = {
  id: 'th-meeting',
  title: 'Встреча с Иваном',
  workspace_id: 'ws-report',
  model: 'chatgpt/gpt-6-luna',
  events: [
    { type: 'user_message', text: 'Встретил Ивана Петрова: ищет дизайнера для сайта. Напомни в пятницу прислать ему портфолио и добавь дело.' },
    { type: 'turn_started', turn_id: 'd1', model: 'chatgpt/gpt-6-luna', user_seq: 1 },
    done('c1', 'person_note', 'Записал встречу: Иван Петров'),
    done('c2', 'reminder_add', 'Напомню в пт, 10:00: прислать Ивану портфолио'),
    done('c3', 'task_add', 'Добавил дело: Подобрать портфолио для Ивана · @компьютер'),
    {
      type: 'assistant_message',
      turn_id: 'd1',
      text: 'Готово: встреча записана в карточку Ивана, напоминание — в пятницу в 10:00, дело — в списке «@компьютер». Любой шаг можно отменить прямо здесь.',
      partial: false,
    },
    { type: 'turn_finished', turn_id: 'd1' },
  ],
}
const PROJECT_THREADS = [
  MEETING_THREAD,
  { id: 'th-kitchen', title: 'Смета кухни', workspace_id: 'ws-report', events: [{ type: 'user_message', text: 'Сравни смету от Олега с прошлой' }] },
  { id: 'th-plan', title: 'План на неделю', pinned: true, events: [{ type: 'user_message', text: 'итоги недели' }] },
  ...(DATA.threads ?? []),
]
const REPORT_WITH_CHATS = {
  ...REPORT,
  threads: [
    { id: 'th-meeting', title: 'Встреча с Иваном', status: 'idle', created_at: '2026-12-03T10:00:00Z', updated_at: '2026-12-03T10:05:00Z', workspace_id: 'ws-report', workspace: 'Отчёт' },
    { id: 'th-kitchen', title: 'Смета кухни', status: 'idle', created_at: '2026-12-02T16:00:00Z', updated_at: '2026-12-02T16:20:00Z', workspace_id: 'ws-report', workspace: 'Отчёт' },
    ...REPORT.threads,
  ],
}

// A Gantt chart in a chat answer (add-chat-diagrams), as `diagram_data` returns it.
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
const DIAGRAM_THREAD = {
  id: 'th-gantt',
  title: 'План ремонта',
  model: 'chatgpt/gpt-6-luna',
  events: [
    { type: 'user_message', text: 'Нарисуй Гант ремонта кухни' },
    { type: 'turn_started', turn_id: 'g1', model: 'chatgpt/gpt-6-luna', user_seq: 1 },
    {
      type: 'assistant_message',
      turn_id: 'g1',
      text: `План по датам из задач проекта: замер — критичный, покраска стен идёт сейчас.\n\n\`\`\`mermaid\n${GANTT}\n\`\`\``,
      partial: false,
    },
    { type: 'turn_finished', turn_id: 'g1' },
  ],
}

type Shot = [name: string, route: string, extra: FakeOptions, step?: (p: Page) => Promise<void>, mode?: 'simple' | 'extended']

// Nav v2 screens in the order of the README.
const SHOTS: Shot[] = [
  [
    'wizard',
    '',
    { firstRun: true, running: false, defaultModel: null },
    async (p) => {
      await p.getByTestId('wizard').getByRole('heading', { level: 2, name: 'Установим помощника' }).waitFor()
      // the wizard focuses its heading for screen readers; drop the focus ring for the picture
      await p.evaluate(() => (document.activeElement as HTMLElement | null)?.blur())
    },
  ],
  ['today', '#/today', { brief: BRIEF, reminders: REMINDERS }],
  ['inbox-split', '#/inbox', SPLIT_INBOX],
  [
    'chat-done',
    '#/chat/th-meeting',
    { workspaces: [REPORT_WITH_CHATS], threads: PROJECT_THREADS },
    async (p) => {
      await p.getByTestId('done-line').nth(2).waitFor()
      await p.getByRole('button', { name: 'Проект разговора: Отчёт' }).waitFor()
    },
  ],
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
  [
    'chat-diagram',
    '#/chat/th-gantt',
    { threads: [DIAGRAM_THREAD, ...(DATA.threads ?? [])] },
    async (p) => {
      await p.getByRole('img', { name: 'Диаграмма: Ремонт кухни' }).locator('svg').waitFor({ timeout: 15_000 })
      await p.waitForTimeout(500)
    },
  ],
  [
    'project-chats',
    '#/projects/ws-report',
    { workspaces: [REPORT_WITH_CHATS, APP], projects: [OUTCOME_Q4, OUTCOME_SITE], threads: PROJECT_THREADS },
    async (p) => {
      await p.getByRole('table', { name: 'Разговоры' }).waitFor()
    },
  ],
  [
    'people-prep',
    '#/people/p-ivan',
    { people: PEOPLE },
    async (p) => {
      await p.getByRole('button', { name: 'Подготовиться к встрече' }).click()
      await p.getByTestId('person-prep').waitFor()
      await p.waitForTimeout(300)
    },
  ],
  [
    'palette',
    '#/today',
    { brief: BRIEF, people: PEOPLE },
    async (p) => {
      await p.getByRole('navigation', { name: 'Little Helper' }).waitFor()
      await p.keyboard.press('Meta+k')
      await p.getByRole('combobox', { name: 'Поиск и команды' }).fill('отчёт')
      await p.getByRole('option').nth(2).waitFor()
      await p.waitForTimeout(300)
    },
  ],
  ['goals', '#/goals', { goals: [RUN, ENGLISH, READING], proposal: PROPOSAL }],
  // add-gantt: the «План» tab of a goal with the critical chain (Extended)
  [
    'goal-plan',
    '#/goals/g-run',
    { goals: [RUN, ENGLISH, READING], plans: { 'goal:g-run': PLAN } },
    async (p) => {
      await p.getByRole('tab', { name: 'План' }).click()
      await p.getByRole('checkbox', { name: 'Критическая цепочка' }).check()
      await p.getByTestId('gantt-bar').first().waitFor()
      await p.waitForTimeout(300)
    },
    'extended',
  ],
  // add-reflection-sankey: «Куда ушло время» in the weekly review, compared with the week before
  [
    'review-flows',
    '#/review',
    { flows: FLOWS },
    async (p) => {
      const panel = p.getByTestId('flows')
      await panel.scrollIntoViewIfNeeded()
      await p.getByRole('img', { name: /Потоки за/ }).first().waitFor()
      await p.waitForTimeout(300)
    },
  ],
  [
    'search',
    '#/search/' + encodeURIComponent('итоговый бюджет'),
    { files: FILES, workspaces: [Q4_WORKSPACE] },
    async (p) => {
      await p.getByTestId('search-group').first().waitFor()
    },
  ],
  [
    'settings-keys',
    '#/settings/keys',
    { secrets: ['openrouter'], chatgpt: { signedIn: true } },
    async (p) => {
      await p.getByTestId('tg-link').waitFor()
    },
  ],
  [
    'settings-voice',
    '#/today',
    { brief: BRIEF, speech: { piperReady: ['piper:ru_RU-irina-medium'] } },
    async (p) => {
      // through the sidebar: a hash-only goto can wait for a load that WebKit never fires
      await p.getByRole('link', { name: 'Настройки' }).click()
      await p.getByRole('button', { name: 'Голос' }).click()
      await p.getByRole('list', { name: 'Естественные голоса' }).waitFor()
      await p.waitForTimeout(300)
    },
  ],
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
const DARK = new Set(['chat-done', 'goal-plan', 'review-flows'])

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
