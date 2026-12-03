// WebKit runs of the first-run wizard (change add-onboarding-wizard) and Settings → «Ключи и
// Telegram» (add-settings-secrets-telegram) against the fake app bridge, in both themes, with
// an accessibility check on every step.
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

for (const theme of ['light', 'dark'] as const) {
  test(`first run: service, ChatGPT, model, modules, try (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme })
    const page = await context.newPage()
    const problems: string[] = []
    page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, { firstRun: true, running: false, defaultModel: null, delay: 20 })
    await page.goto('/')
    const wizard = page.getByTestId('wizard')
    await expect(wizard.getByRole('heading', { level: 2, name: 'Установим помощника' })).toBeVisible()
    await expect(wizard).toContainText('Разрешать всегда')
    await page.screenshot({ path: `test-results/wizard-service-${theme}.png` })
    expect(await axe(page), 'service').toEqual([])
    await page.getByRole('button', { name: 'Установить службу' }).click()
    await expect(page.getByText('Служба работает · версия 0.3.0')).toBeVisible()
    await page.getByRole('button', { name: 'Дальше' }).click()

    await expect(page.getByRole('heading', { level: 2, name: 'Кто будет отвечать?' })).toBeVisible()
    await page.getByRole('button', { name: 'Войти через ChatGPT', exact: true }).click()
    await expect(page.getByText(/Открыл браузер/)).toBeVisible()
    expect(await axe(page), 'signing in').toEqual([])
    await expect(page.getByText('Вы вошли: marina@example.com')).toBeVisible()
    await page.screenshot({ path: `test-results/wizard-auth-${theme}.png` })
    await page.getByRole('button', { name: 'Дальше' }).click()

    await expect(page.getByRole('heading', { level: 2, name: 'Модель по умолчанию' })).toBeVisible()
    await expect(page.getByRole('button', { name: 'Дальше' })).toBeEnabled()
    expect(await axe(page), 'model').toEqual([])
    await page.getByRole('button', { name: 'Дальше' }).click()

    await expect(page.getByRole('heading', { level: 2, name: 'Что включить' })).toBeVisible()
    await page.getByRole('switch', { name: 'Дела и входящие' }).click()
    await page.getByRole('button', { name: 'Подключить' }).click()
    await expect(page.getByTestId('cal-explain')).toBeVisible()
    await page.screenshot({ path: `test-results/wizard-modules-${theme}.png` })
    expect(await axe(page), 'modules').toEqual([])
    await page.getByRole('button', { name: 'Продолжить' }).click()
    await expect(page.getByText('подключён', { exact: true })).toBeVisible()
    await page.getByRole('button', { name: 'Дальше' }).click()

    await expect(page.getByRole('heading', { level: 2, name: 'Готово. Попробуйте' })).toBeVisible()
    expect(await axe(page), 'try').toEqual([])
    await page.getByRole('button', { name: /Запомни: я пью чай без сахара/ }).click()
    await expect(page.getByTestId('wizard')).toHaveCount(0)
    await expect(page.getByRole('combobox', { name: 'Сообщение' })).toBeVisible()
    expect(problems).toEqual([])
    await context.close()
  })

  test(`settings: keys and Telegram pairing by QR (${theme})`, async ({ browser }) => {
    const context = await browser.newContext({ bypassCSP: true, colorScheme: theme })
    const page = await context.newPage()
    await page.addInitScript((t) => localStorage.setItem('lh.theme', t), theme)
    await withFake(page, { secrets: ['anthropic'] })
    await page.goto('/#/settings/keys')
    await expect(page.getByTestId('key-anthropic')).toContainText('задан')
    await page.getByRole('button', { name: 'Добавить ключ: OpenRouter' }).click()
    await page.getByLabel('Ключ OpenRouter').fill('sk-or-e2e')
    await page.getByLabel('Ключ OpenRouter').press('Enter')
    await expect(page.getByTestId('key-openrouter')).toContainText('задан')
    await expect(page.getByTestId('tg-link')).toContainText('t.me/little_helper_bot?start=K7Q29F')
    await expect(page.getByRole('img', { name: /QR-код/ })).toBeVisible()
    await page.screenshot({ path: `test-results/settings-keys-qr-${theme}.png`, fullPage: true })
    expect(await axe(page)).toEqual([])
    await expect(page.locator('body')).not.toContainText('sk-or-e2e')
    await context.close()
  })
}
