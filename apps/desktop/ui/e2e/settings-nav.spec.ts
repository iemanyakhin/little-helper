// Settings section menu in WebKit: the open section is the highlighted one (bug 2026-12-03:
// «Общие» stayed highlighted whatever section was open).
import { expect, test } from '@playwright/test'
import { withFake } from './fake.ts'

test('the settings menu highlights the open section', async ({ page }) => {
  await withFake(page, {})
  await page.goto('/#/settings')
  const nav = page.getByRole('navigation', { name: 'Разделы настроек' })
  const bg = (name: string) => nav.getByRole('button', { name, exact: true }).evaluate((el) => getComputedStyle(el).backgroundColor)
  const plain = await bg('MCP')
  expect(await bg('Общие')).not.toBe(plain)
  for (const name of ['Голос', 'Модели', 'Ключи и Telegram']) {
    await nav.getByRole('button', { name, exact: true }).click()
    await page.mouse.move(900, 700)
    await expect(page.getByRole('heading', { level: 1 })).toContainText(name)
    await expect(nav.getByRole('button', { name, exact: true })).toHaveAttribute('aria-current', 'page')
    await expect.poll(() => bg('Общие'), { message: '«Общие» is not highlighted' }).toBe(plain)
    await expect.poll(() => bg(name), { message: `${name} is highlighted` }).not.toBe(plain)
  }
})
