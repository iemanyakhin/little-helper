// reduce-tool-approvals (desktop-app «Approval cards»): a shell command card shows the command,
// the working folder and why it asks again; the collapsed shell_read line shows its command.
import { expect, test } from '@playwright/test'
import { withFake } from './fake.ts'

const CMD = 'unzip -p budget.xlsx xl/sharedStrings.xml'
const REASON =
  'После чтения файла или страницы каждое внешнее действие подтверждается — защита от подсказок в документах. «Разрешить для этой ветки» здесь не действует.'
const LONG = `unzip -p budget.xlsx xl/worksheets/sheet1.xml | tr '<' '\\n' | grep -E '^(c r=|v>)' ${'| head -n 400 '.repeat(15)}`

const DATA = {
  threads: [
    {
      id: 'th-1',
      title: 'Бюджет поездки',
      events: [
        { type: 'user_message', text: 'Какой итоговый бюджет поездки?' },
        { type: 'turn_started', turn_id: 't1', model: 'm', user_seq: 1 },
        { type: 'tool_call', turn_id: 't1', call_id: 'r1', tool: 'shell_read', args: { command: LONG, workdir: '~/Documents/Trip' } },
        { type: 'tool_result', turn_id: 't1', call_id: 'r1', tool: 'shell_read', content: 'exit code: 0', is_error: false, duration_ms: 40, untrusted: true },
        { type: 'tool_call', turn_id: 't1', call_id: 'c1', tool: 'shell_run', args: { command: CMD, workdir: '~/Documents/Trip' } },
        {
          type: 'approval_requested',
          turn_id: 't1',
          call_id: 'c1',
          tool: 'shell_run',
          args: { command: CMD, workdir: '~/Documents/Trip' },
          risk: 'external',
          details: `command: ${CMD}\nworkdir: /Users/me/Documents/Trip\nnetwork: denied\ntimeout: 120 s\nsandbox: Seatbelt`,
          reason: REASON,
        },
      ],
    },
  ],
}

test('shell approval card shows command, folder and reason; tool line shows the command', async ({ page }) => {
  await withFake(page, DATA)
  await page.goto('/#/chat/th-1')
  const card = page.getByTestId('approval')
  await expect(card).toBeVisible()
  await expect(card.getByRole('heading')).toContainText(`Выполнить команду: ${CMD}`)
  await expect(card).toContainText('workdir: /Users/me/Documents/Trip')
  await expect(card.getByTestId('approval-reason')).toContainText('защита от подсказок в документах')
  const line = page.getByTestId('tool-line').filter({ hasText: 'Посмотрел командой' })
  await expect(line).toContainText('Посмотрел командой: unzip -p budget.xlsx')
  await expect(line).toContainText('…')
  await line.getByRole('button').first().click()
  await expect(line).toContainText('Папка: ~/Documents/Trip')
  await expect(line).toContainText('| head -n 400 | head -n 400')
  await page.screenshot({ path: 'test-results/approval-shell-reason.png' })
})
