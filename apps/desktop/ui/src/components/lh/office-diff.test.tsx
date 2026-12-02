// Spec: office-edit — «Approval card shows the office diff» (change add-office-edit-xlsx).
import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { parseOfficeDiff } from '@/lib/chat/format'
import { approval } from '@/lib/chat/view-models'
import type { ApprovalEntry } from '@/lib/chat/stream'
import { renderWith } from '@/test-utils'
import { ApprovalCard } from './approval-card'

const rows = Array.from({ length: 8 }, (_, i) => `Q4!E${i + 2}\t\t${(i + 1) * 1000}`)
const DETAILS = [
  'office diff: /Users/me/Документы/budget.xlsx · 11 change(s)',
  'Q4!E1\t\tФакт Q4',
  ...rows,
  'Q4!E14\t=SUM(D2:D13)\t=SUM(E2:E13)',
  '… 1 more',
  'preview before: /c/before/page.png',
  'preview after: /c/after/page.png',
].join('\n')

const entry = (details: string | null): ApprovalEntry =>
  ({
    kind: 'approval',
    key: 1,
    turnId: 't',
    callId: 'e1',
    tool: 'office_edit',
    risk: 'write',
    args: { path: 'budget.xlsx', ops: [] },
    details,
    reason: null,
    status: 'pending',
  }) as unknown as ApprovalEntry

describe('office edit approval', () => {
  it('parses the daemon diff', () => {
    const d = parseOfficeDiff(DETAILS)!
    expect(d.path).toBe('/Users/me/Документы/budget.xlsx')
    expect(d.total).toBe(11)
    expect(d.changes).toHaveLength(10)
    expect(d.changes[9]).toEqual({ where: 'Q4!E14', before: '=SUM(D2:D13)', after: '=SUM(E2:E13)' })
    expect(d.previews).toEqual({ before: '/c/before/page.png', after: '/c/after/page.png' })
    expect(parseOfficeDiff('command: ls')).toBeNull()
    expect(parseOfficeDiff('office diff: /a.docx · 1 change(s)\nЛист1!5:6\t\t+2 empty row(s)')!.changes[0].after).toBe(
      'вставлено строк: 2',
    )
  })

  it('card shows the cell table, the undo line and all rows on demand', async () => {
    const a = approval(entry(DETAILS))
    expect(a.title).toBe('Изменить документ budget.xlsx')
    expect(a.details).toBeUndefined()
    renderWith(<ApprovalCard approval={a} onDecide={vi.fn()} />)
    const table = screen.getByRole('table')
    const head = within(table).getAllByRole('columnheader').map((h) => h.textContent)
    expect(head).toEqual(['Где', 'Было', 'Стало'])
    // first rows only, then the link
    expect(within(table).getAllByRole('row')).toHaveLength(1 + 6)
    const first = within(table).getAllByRole('row')[1]
    expect(first.querySelector('td.muted')?.textContent).toBe('—')
    expect(first.querySelector('td.add')?.textContent).toContain('Факт Q4')
    expect(screen.getByText(/Можно отменить: предыдущая версия сохранится/)).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Показать все 10 изменений →' }))
    expect(within(table).getAllByRole('row')).toHaveLength(1 + 10)
    const last = within(table).getAllByRole('row')[10]
    expect(last.querySelector('td.del')?.textContent).toContain('=SUM(D2:D13)')
    expect(screen.getByText(/^и ещё 1 —/)).toBeInTheDocument()
  })

  it('without an office diff the card falls back to the details text', () => {
    const a = approval(entry('something else'))
    expect(a.office).toBeUndefined()
    expect(a.details).toBe('something else')
  })
})
