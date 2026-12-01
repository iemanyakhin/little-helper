// Small views over task items for Today and Actions (add-ui-modes). The "what now" ranking
// belongs to the daemon (`GET /v1/now`, add-tasks-lists); until it is on main, Today shows
// overdue and due-today items picked here and says so.

import type { TaskItem } from '@/lib/api'

const pad = (n: number) => String(n).padStart(2, '0')

/** Local date `YYYY-MM-DD` of `d`. */
export const localDate = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`

/** The due date (`YYYY-MM-DD`) of an item, as computed by the daemon. */
export const dueDate = (i: TaskItem) => i.due?.value?.slice(0, 10) ?? null

export type Urgency = 'overdue' | 'today'

export function urgency(i: TaskItem, today: string): Urgency | null {
  const d = dueDate(i)
  if (!d) return null
  if (d < today) return 'overdue'
  return d === today ? 'today' : null
}

/** Overdue first, then due today; by due date, then age. */
export function dueNow(items: TaskItem[], today: string): (TaskItem & { urgency: Urgency })[] {
  return items
    .flatMap((i) => {
      const u = urgency(i, today)
      return u ? [{ ...i, urgency: u }] : []
    })
    .sort((a, b) => (dueDate(a)! < dueDate(b)! ? -1 : dueDate(a)! > dueDate(b)! ? 1 : a.created_at < b.created_at ? -1 : 1))
}

/** Items grouped by their first context (items without one last), groups sorted by name. */
export function byContext(items: TaskItem[], none: string): [string, TaskItem[]][] {
  const m = new Map<string, TaskItem[]>()
  for (const i of items) {
    const c = i.contexts[0] ?? ''
    m.set(c, [...(m.get(c) ?? []), i])
  }
  return [...m.entries()]
    .sort(([a], [b]) => (a === '' ? 1 : b === '' ? -1 : a.localeCompare(b, 'ru')))
    .map(([c, list]) => [c || none, list])
}
