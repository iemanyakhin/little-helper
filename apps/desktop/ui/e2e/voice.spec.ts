// voice-input in WebKit against the fake app bridge and the fake microphone, in both themes,
// with axe on the recording panel, the inline model offer, the explanation and the ⌥Space panel
// (changes add-voice-input, simplify-voice-ux).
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

const SAID = 'Позвонить Ивану послезавтра в 10'

for (const theme of ['light', 'dark'] as const) {
  test(`voice input: inline setup, recording, ⌥Space, Inbox (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, { productivity: true, stt: { model: 'missing' }, micExplained: false })
    await page.goto('/')
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
    const box = page.getByRole('combobox', { name: 'Сообщение' })
    await expect(box).toBeVisible()

    // first use: the model is offered inline (no dialog), then the explanation before the macOS prompt
    await page.getByRole('button', { name: 'Голосовой ввод' }).click()
    const offer = page.getByRole('group', { name: 'Нужна модель распознавания речи' })
    await expect(offer).toBeVisible()
    await expect(page.getByRole('dialog')).toHaveCount(0)
    expect(await axe(page), 'model offer').toEqual([])
    await page.screenshot({ path: `test-results/voice-offer-${theme}.png` })
    await offer.getByRole('button', { name: 'Скачать модель (488 МБ)' }).click()
    const dialog = page.getByRole('dialog')
    await expect(dialog.getByText('macOS спросит доступ к микрофону')).toBeVisible({ timeout: 5000 })
    expect(await axe(page), 'explanation').toEqual([])
    await page.screenshot({ path: `test-results/voice-explain-${theme}.png` })
    await dialog.getByRole('button', { name: 'Продолжить' }).click()

    // recording: level meter and «Отменить»
    const panel = page.getByRole('group', { name: 'Идёт запись' })
    await expect(panel).toBeVisible()
    await expect(panel.getByRole('meter', { name: 'Громкость' })).not.toHaveAttribute('aria-valuenow', '0')
    expect(await axe(page), 'recording').toEqual([])
    await page.screenshot({ path: `test-results/voice-recording-${theme}.png` })
    await page.getByRole('button', { name: 'Готово: распознать' }).click()
    await expect(box).toHaveValue(SAID)

    // push-to-talk: hold ⌥Space, release
    await box.fill('')
    await box.focus()
    await page.keyboard.down('Alt')
    await page.keyboard.down('Space')
    await expect(panel).toBeVisible()
    await page.waitForTimeout(500) // held: push-to-talk ends on release
    await page.keyboard.up('Space')
    await page.keyboard.up('Alt')
    await expect(box).toHaveValue(SAID)

    // ⌥Space with no field focused: a tap starts hands-free dictation into the composer
    await box.fill('')
    await page.locator('body').focus()
    await page.keyboard.press('Alt+Space')
    await expect(panel).toBeVisible()
    await page.keyboard.press('Alt+Space')
    await expect(box).toHaveValue(SAID)

    // the Inbox field: a dictated thought is saved at once, the toast offers «Отменить»
    await page.goto('/#/inbox')
    const field = page.getByRole('textbox', { name: 'Записать мысль…' })
    const form = page.getByTestId('capture-field')
    await form.getByRole('button', { name: 'Голосовой ввод' }).click()
    await form.getByRole('button', { name: 'Готово: распознать' }).click()
    await expect(page.getByRole('button', { name: 'Отменить' }).last()).toBeVisible()
    await expect(field).toHaveValue('')
    expect(await axe(page), 'inbox').toEqual([])
    await page.screenshot({ path: `test-results/voice-inbox-saved-${theme}.png` })

    // a page without a field: ⌥Space records a thought for the Inbox in a floating panel
    await page.goto('/#/memory')
    await page.keyboard.down('Alt')
    await page.keyboard.down('Space')
    await expect(page.getByText('Мысль голосом → во «Входящие»')).toBeVisible()
    expect(await axe(page), 'global panel').toEqual([])
    await page.screenshot({ path: `test-results/voice-global-${theme}.png` })
    await page.waitForTimeout(500)
    await page.keyboard.up('Space')
    await page.keyboard.up('Alt')
    await expect(page.getByText('Мысль голосом → во «Входящие»')).toBeHidden()
    expect(problems).toEqual([])
    await context.close()
  })
}
