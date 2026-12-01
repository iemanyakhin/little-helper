// Small views over task items for Today and Actions (add-ui-modes). The "what now" ranking
// and its reasons come from the daemon (`GET /v1/now`, add-tasks-lists); here they are only
// shown.

import type { TaskItem } from '@/lib/api'

const pad = (n: number) => String(n).padStart(2, '0')

/** Local date `YYYY-MM-DD` of `d`. */
export const localDate = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`

export type Urgency = 'overdue' | 'today'

/** Urgency of a ranked action, from the daemon's reasons. */
export function urgencyOf(reasons: string[]): Urgency | null {
  if (reasons.some((r) => r.startsWith('overdue since '))) return 'overdue'
  return reasons.includes('due today') ? 'today' : null
}

/** A daemon reason (`overdue since 2026-11-30`, `due today`, `fits 15 min`, …) in Russian; unknown ones as is. */
export function reasonText(r: string): string {
  const m = (re: RegExp) => r.match(re)?.[1]
  let v: string | undefined
  if ((v = m(/^overdue since (.+)$/))) return `срок прошёл ${v}`
  if (r === 'due today') return 'срок сегодня'
  if (r === 'due date to clarify') return 'срок уточнить'
  if ((v = m(/^due (.+)$/))) return `срок ${v}`
  if ((v = m(/^context (.+)$/))) return `контекст ${v}`
  if ((v = m(/^fits (\d+) min$/))) return `успеть за ${v} мин`
  if (r === 'no estimate') return 'без оценки времени'
  if ((v = m(/^energy (.+)$/))) return `энергия ${v}`
  return r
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
