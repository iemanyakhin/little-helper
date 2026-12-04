// desktop-speech (change add-tts) in WebKit against the fake app bridge, whose speaker never
// makes a sound: «Озвучить» with pause/stop and progress, `/say`, the voice settings, in both
// themes, with an accessibility check while a reading runs.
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
  speech: { paragraphMs: 60_000 },
  threads: [
    {
      id: 'th',
      title: 'План на завтра',
      events: [
        { type: 'user_message', text: 'Какой план на завтра?' },
        { type: 'turn_started', turn_id: 't1', model: 'fake/echo' },
        {
          type: 'assistant_message',
          turn_id: 't1',
          text: '**Утро:** спорт и разбор почты.\n\n```sh\nlh brief\n```\n\nВ 15:00 созвон с Олегом, подробности: https://example.com.',
          partial: false,
        },
        { type: 'turn_finished', turn_id: 't1', stop_reason: 'end_turn', usage: {} },
      ],
    },
  ],
}

for (const theme of ['light', 'dark'] as const) {
  test(`reading aloud: button, controls, /say and settings (${theme})`, async ({ browser }) => {
    test.setTimeout(60_000)
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, DATA)
    await page.goto('/#/chat/th')
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
    const answer = page.getByTestId('msg-assistant')

    // «Озвучить» → pause/stop and a progress bar under the answer
    await answer.getByRole('button', { name: 'Озвучить' }).click()
    const controls = answer.getByRole('group', { name: 'Озвучивание' })
    await expect(controls.getByRole('progressbar', { name: 'Прогресс озвучивания' })).toHaveAttribute('aria-valuetext', 'абзац 1 из 2')
    await controls.getByRole('button', { name: 'Пауза' }).click()
    await expect(controls.getByRole('button', { name: 'Продолжить' })).toBeVisible()
    await page.screenshot({ path: `test-results/speech-controls-${theme}.png` })
    expect(await axe(page)).toEqual([])
    await controls.getByRole('button', { name: 'Остановить озвучивание' }).click()
    await expect(answer.getByRole('button', { name: 'Озвучить' })).toBeVisible()

    // `/say <text>`: no model call, the bar above the composer
    const input = page.getByRole('combobox', { name: 'Сообщение' })
    await input.fill('/say Проверка голоса')
    await input.press('Escape')
    await input.press('Enter')
    const bar = page.getByTestId('speech-bar')
    await expect(bar).toBeVisible()
    await page.screenshot({ path: `test-results/speech-bar-${theme}.png` })
    expect(await axe(page)).toEqual([])
    // a new message stops it
    await input.fill('Спасибо')
    await input.press('Enter')
    await expect(bar).toBeHidden()
    const spoken = await page.evaluate(() => (window as unknown as { __LH_FAKE__: { spoken: { text: string; source: string }[] } }).__LH_FAKE__.spoken)
    expect(spoken.map((s) => s.source)).toEqual(['msg:th:3', 'say'])

    // Settings → Голос (through the sidebar: a hash-only goto can wait for a load that WebKit
    // never fires)
    await page.getByRole('link', { name: 'Настройки' }).click()
    await page.getByRole('button', { name: 'Голос' }).click()
    const ru = page.getByRole('combobox', { name: 'Голос для русского' })
    await expect(ru).toBeEnabled()
    await ru.selectOption('Milena')
    await page.screenshot({ path: `test-results/speech-settings-${theme}.png` })
    expect(await axe(page)).toEqual([])

    // natural voices (simplify-voice-ux): download with progress, sample, choose
    const natural = page.getByRole('list', { name: 'Естественные голоса' })
    await natural.getByRole('button', { name: 'Скачать Ирина — женский, русский' }).click()
    await expect(natural.getByRole('progressbar', { name: 'Скачивание голоса Ирина' })).toBeVisible()
    expect(await axe(page), 'downloading').toEqual([])
    await natural.getByRole('button', { name: 'Прослушать голос Ирина' }).click({ timeout: 5000 })
    await natural.getByRole('button', { name: 'Выбрать голос Ирина' }).click()
    await expect(natural.getByText('Читает сейчас')).toBeVisible()
    await page.screenshot({ path: `test-results/speech-natural-${theme}.png`, fullPage: true })
    expect(await axe(page), 'natural voices').toEqual([])
    expect(problems).toEqual([])
    await context.close()
  })
}
