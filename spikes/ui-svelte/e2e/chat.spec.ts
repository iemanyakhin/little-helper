import { expect, test } from '@playwright/test'

test('chat: stream, approval, ⌘K (WebKit)', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('textbox').fill('Обнови заметку с планом')
  await page.keyboard.press('Enter')
  await expect(page.getByTestId('approval')).toBeVisible({ timeout: 15_000 })
  await page.getByRole('button', { name: 'Разрешить для этой ветки' }).click()
  await expect(page.getByText(/Готово: план обновлён/)).toBeVisible()
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0)

  // Second edit in the same thread is auto-approved.
  await page.getByRole('textbox').fill('Ещё раз обнови заметку')
  await page.keyboard.press('Enter')
  await expect(page.getByText(/Разрешено автоматически/)).toBeVisible({ timeout: 15_000 })

  await page.keyboard.press('Meta+k')
  await page.keyboard.type('ctujlyz')
  await expect(page.getByRole('option').first()).toHaveText(/Сегодня/)
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).toBeHidden()
})
