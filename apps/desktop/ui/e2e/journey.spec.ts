// «Full journey»: the main path of docs/acceptance/e2e-scenario.md through the desktop UI in one
// run per theme, against the fake app bridge (no daemon): first-run wizard → capture → clarify a
// split card → Today → ⌘K document search → goal check-in → person and meeting prep → chat
// organisation (move, delete + undo) → diagrams → Settings. Every screen gets an accessibility
// check and no page error may happen on the way. The detailed checks of each screen live in
// their own specs; this one proves the screens work one after another in one session.
import { createRequire } from 'node:module'
import { expect, test, type Page } from '@playwright/test'
import { RUN } from '../src/testing/goals-fixtures.ts'
import { PEOPLE } from '../src/testing/people-fixtures.ts'
import { APP, REPORT } from '../src/testing/projects-fixtures.ts'
import { FILES, Q4_WORKSPACE } from '../src/testing/search-fixtures.ts'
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

// what diagram_data returns for a task project (see crates/lhd/tests/it/diagrams.rs)
const GANTT = [
  'gantt',
  '    title Отчёт Q4',
  '    dateFormat YYYY-MM-DD',
  '    axisFormat %d.%m',
  '    section Задачи',
  '    Собрать цифры :done, t1, 2026-11-25, 2026-11-27',
  '    Написать выводы :active, t2, 2026-12-05, 2026-12-08',
].join('\n')
const MINDMAP = ['mindmap', '  root((Отчёт Q4))', '    Следующие действия', '      Написать выводы'].join('\n')

const DATA = {
  firstRun: true,
  running: false,
  defaultModel: null,
  delay: 20,
  inbox: [{ id: 'i-split', text: 'купить батарейки для пульта, записаться к стоматологу завтра', channel: 'telegram' }],
  suggestions: {
    'i-split': {
      kind: 'action',
      next_action: 'Купить батарейки для пульта',
      context: '@город',
      parts: [
        { text: 'купить батарейки для пульта', kind: 'action', next_action: 'Купить батарейки для пульта', context: '@город' },
        { text: 'записаться к стоматологу завтра', kind: 'action', next_action: 'Записаться к стоматологу', context: '@телефон', due_phrase: 'завтра', due: { text: 'завтра', display: 'завтра' } },
      ],
    },
  },
  tasks: [{ id: 'k-report', title: 'Написать выводы отчёта Q4', contexts: ['@компьютер'], estimate_min: 30 }],
  goals: [RUN],
  people: PEOPLE,
  files: FILES,
  workspaces: [REPORT, APP, Q4_WORKSPACE],
  secrets: ['anthropic'],
  threads: [
    {
      id: 'th-plan',
      title: 'План отчёта Q4',
      events: [
        { type: 'user_message', text: 'Нарисуй Гант и карту по проекту «Отчёт Q4»' },
        { type: 'turn_started', turn_id: 't1', model: 'fake/echo' },
        { type: 'assistant_message', turn_id: 't1', text: `По датам из задач:\n\n\`\`\`mermaid\n${GANTT}\n\`\`\`\n\nКарта:\n\n\`\`\`mermaid\n${MINDMAP}\n\`\`\``, partial: false },
        { type: 'turn_finished', turn_id: 't1' },
      ],
    },
    { id: 'th-old', title: 'Черновик письма', events: [{ type: 'user_message', text: 'набросай письмо' }] },
  ],
}

for (const theme of ['light', 'dark'] as const) {
  test(`full journey through the main screens (${theme})`, async ({ browser }) => {
    test.setTimeout(120_000)
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme, reducedMotion: 'reduce' })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, DATA)
    const nav = page.getByRole('navigation', { name: 'Little Helper' })

    // 1. First run: service, ChatGPT, model, modules (productivity on), try
    await page.goto('/')
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
    const wizard = page.getByTestId('wizard')
    await expect(wizard.getByRole('heading', { level: 2, name: 'Установим помощника' })).toBeVisible()
    expect(await axe(page), 'wizard').toEqual([])
    await page.getByRole('button', { name: 'Установить службу' }).click()
    await expect(page.getByText(/Служба работает/)).toBeVisible()
    await page.getByRole('button', { name: 'Дальше' }).click()
    await page.getByRole('button', { name: 'Войти через ChatGPT', exact: true }).click()
    await expect(page.getByText(/Вы вошли/)).toBeVisible()
    await page.getByRole('button', { name: 'Дальше' }).click()
    await expect(page.getByRole('heading', { level: 2, name: 'Модель по умолчанию' })).toBeVisible()
    await page.getByRole('button', { name: 'Дальше' }).click()
    await page.getByRole('switch', { name: 'Дела и входящие' }).click()
    await page.getByRole('button', { name: 'Дальше' }).click()
    await expect(page.getByRole('heading', { level: 2, name: 'Готово. Попробуйте' })).toBeVisible()
    await page.getByRole('button', { name: /Запомни: я пью чай без сахара/ }).click()
    await expect(page.getByTestId('wizard')).toHaveCount(0)
    await expect(page.getByRole('combobox', { name: 'Сообщение' })).toBeVisible()

    // 2. Capture a thought, then clarify the split card from Telegram: both parts become actions
    await nav.getByRole('link', { name: /^Входящие/ }).click()
    await page.getByRole('textbox', { name: 'Записать мысль…' }).fill('позвонить в автосервис')
    await page.keyboard.press('Enter')
    await expect(page.getByText('Записано во «Входящие»', { exact: true })).toBeVisible()
    const split = page.getByTestId('inbox-item').filter({ hasText: 'купить батарейки для пульта' })
    await expect(split.getByTestId('inbox-part')).toHaveCount(2)
    await page.screenshot({ path: `test-results/journey-inbox-${theme}.png` })
    expect(await axe(page), 'inbox').toEqual([])
    await split.getByRole('button', { name: 'Принять все 2' }).click()
    await expect(page.getByTestId('inbox-item').filter({ hasText: 'купить батарейки для пульта' })).toHaveCount(0)

    // 3. Today: what to do now
    await nav.getByRole('link', { name: /^Сегодня/ }).click()
    await expect(page.getByText('Записаться к стоматологу').first()).toBeVisible()
    await page.screenshot({ path: `test-results/journey-today-${theme}.png` })
    expect(await axe(page), 'today').toEqual([])

    // 4. ⌘K → search the documents, hits with locators
    await page.keyboard.press('Meta+k')
    await page.getByRole('dialog').getByRole('combobox').fill('итоговый бюджет')
    await page.getByRole('option', { name: /Искать «итоговый бюджет» в документах/ }).click()
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Поиск по документам')
    await expect(page.getByTestId('search-group').first()).toContainText('Лист1!A4')
    expect(await axe(page), 'search').toEqual([])

    // 5. Goals: check-in moves the progress
    await nav.getByRole('link', { name: /^Цели/ }).click()
    await page.getByTestId('goal-card').first().click()
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(RUN.title)
    await page.getByRole('textbox', { name: 'Новое значение: Длинная пробежка' }).fill('15')
    await page.getByRole('button', { name: 'Отметить' }).click()
    await expect(page.getByText('15 / 21 км')).toBeVisible()
    expect(await axe(page), 'goal').toEqual([])

    // 6. People: a person's page and «Подготовиться к встрече»
    await nav.getByRole('link', { name: /^Память/ }).click()
    await page.getByRole('tab', { name: 'Люди' }).click()
    await page.getByTestId('person-row').filter({ hasText: 'Иван Петров' }).click()
    await expect(page.getByRole('heading', { level: 1 })).toContainText('Иван Петров')
    await page.getByRole('button', { name: 'Подготовиться к встрече' }).click()
    await expect(page.getByTestId('person-prep')).toContainText('Что известно')
    expect(await axe(page), 'person').toEqual([])

    // 7. Chats: diagrams in an answer, move to a project, delete and undo
    await nav.getByRole('link', { name: /^Чат/ }).click()
    const list = page.getByRole('complementary', { name: 'Разговоры' })
    await list.getByRole('link', { name: /План отчёта Q4/ }).click()
    const gantt = page.getByRole('img', { name: 'Диаграмма: Отчёт Q4' })
    await expect(gantt.locator('svg')).toBeVisible({ timeout: 15_000 })
    await expect(gantt).toContainText('Написать выводы')
    await expect(page.getByRole('img', { name: 'Диаграмма: карта' }).locator('svg')).toBeVisible({ timeout: 15_000 })
    await expect(page.getByTestId('diagram-failed')).toHaveCount(0)
    await page.screenshot({ path: `test-results/journey-diagrams-${theme}.png` })
    expect(await axe(page), 'diagrams').toEqual([])
    await list.getByRole('button', { name: 'Действия с разговором «План отчёта Q4»' }).click()
    await page.getByRole('menuitem', { name: 'Переместить в проект…' }).hover()
    await page.getByRole('menuitemradio', { name: 'little-helper' }).click()
    await expect(list.getByRole('region', { name: 'little-helper' })).toContainText('План отчёта Q4')
    await list.getByRole('button', { name: 'Действия с разговором «Черновик письма»' }).click()
    await page.getByRole('menuitem', { name: /Удалить/ }).click()
    await expect(list.getByText('Черновик письма')).toHaveCount(0)
    const toast = page.locator('li', { has: page.getByText('Удалено', { exact: true }) })
    await toast.getByRole('button', { name: 'Отменить' }).click()
    await expect(list.getByText('Черновик письма')).toBeVisible()
    expect(await axe(page), 'chats').toEqual([])

    // 8. Settings: keys
    await page.getByRole('link', { name: 'Настройки' }).click()
    await page.goto('/#/settings/keys')
    await expect(page.getByTestId('key-anthropic')).toContainText('задан')
    await page.screenshot({ path: `test-results/journey-settings-${theme}.png` })
    expect(await axe(page), 'settings').toEqual([])

    expect(problems).toEqual([])
    await context.close()
  })
}
