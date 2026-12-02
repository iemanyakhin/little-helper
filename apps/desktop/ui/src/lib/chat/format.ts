// Small text helpers, ported from `public/legacy/format.js` (pure; tests in format.test.ts).

import type { DiffLine, OfficeChange, OfficeDiff } from '@/lib/types'
import type { ModelList } from '@/lib/api'
import { isOutdated } from '@/lib/compat'
import { t } from '@/strings'

/** Cut `s` to `n` characters with an ellipsis. */
export function truncate(s: unknown, n: number): string {
  const chars = Array.from(String(s ?? ''))
  return chars.length > n ? chars.slice(0, n - 1).join('') + '…' : chars.join('')
}

/** Tool arguments on one line, at most 120 characters. */
export function compactArgs(args: unknown): string {
  if (args === null || args === undefined) return ''
  const s = typeof args === 'string' ? args : JSON.stringify(args)
  return truncate(s, 120)
}

/** Error text with the error class, e.g. `[auth] no key`. */
export function errorText(errorClass: string | null | undefined, message: unknown): string {
  return errorClass ? `[${errorClass}] ${message}` : String(message)
}

/** Error from a rejected command (`{code, message}`) or anything else. */
export function commandError(e: unknown): string {
  // the service is older than the app: the update hint instead of a raw 404
  if (isOutdated(e)) return t.serviceOutdated
  if (e && typeof e === 'object' && 'code' in e) {
    const c = e as { code: string; message?: unknown }
    return errorText(c.code, c.message)
  }
  if (e instanceof Error) return e.message
  return String(e)
}

const pad = (n: number) => String(n).padStart(2, '0')

/** "HH:MM" of an RFC 3339 timestamp in local time; the date too when not today. */
export function shortTime(ts: string, now = new Date()): string {
  const d = new Date(ts)
  if (Number.isNaN(d.getTime())) return ''
  const hm = `${pad(d.getHours())}:${pad(d.getMinutes())}`
  const sameDay =
    d.getFullYear() === now.getFullYear() && d.getMonth() === now.getMonth() && d.getDate() === now.getDate()
  return sameDay ? hm : `${pad(d.getDate())}.${pad(d.getMonth() + 1)} ${hm}`
}

/** "DD.MM.YYYY" of an RFC 3339 timestamp in local time. */
export function shortDate(ts: string): string {
  const d = new Date(ts)
  if (Number.isNaN(d.getTime())) return ''
  return `${pad(d.getDate())}.${pad(d.getMonth() + 1)}.${d.getFullYear()}`
}

export interface ModelOption {
  value: string
  label: string
  key: string
}

/** Model addresses offered in the picker: configured models and account catalogs. */
export function modelOptions(list: ModelList | null | undefined): ModelOption[] {
  const out: ModelOption[] = []
  for (const p of list?.providers ?? []) {
    const ids = new Set<string>()
    for (const m of p.catalog ?? []) {
      if (!ids.has(m.id)) out.push({ value: `${p.id}/${m.id}`, label: `${p.id}/${m.id}`, key: p.key })
      ids.add(m.id)
    }
    for (const m of p.models ?? []) {
      if (!ids.has(m)) out.push({ value: `${p.id}/${m}`, label: `${p.id}/${m}`, key: p.key })
      ids.add(m)
    }
  }
  return out
}

/** Key states with which a provider's models can answer now. */
export const USABLE_KEYS = ['ok', 'signed_in', 'not_needed']

/**
 * The first-run default model choice: usable models first (keeping their order), then the
 * rest marked `usable: false`; `selected` is the first usable model (null when there is none).
 */
export function defaultModelChoice(list: ModelList | null | undefined) {
  const all = modelOptions(list).map((o) => ({ ...o, usable: USABLE_KEYS.includes(o.key) }))
  const options = [...all.filter((o) => o.usable), ...all.filter((o) => !o.usable)]
  return { options, selected: options.find((o) => o.usable)?.value ?? null }
}

/** Header of an office edit diff in `approval_requested.details` (lh_office::edit::DIFF_HEADER). */
export const OFFICE_DIFF_HEADER = 'office diff:'

/**
 * The office edit diff (`office diff: <path> · N change(s)`, then `where<TAB>before<TAB>after`
 * lines, `… M more`, `preview before|after: <png>`), or null for other details.
 */
export function parseOfficeDiff(details: string | null | undefined): OfficeDiff | null {
  if (!details?.startsWith(OFFICE_DIFF_HEADER)) return null
  const [head, ...rest] = details.replace(/\n$/, '').split('\n')
  const m = /^office diff: (.*) · (\d+) change\(s\)$/.exec(head)
  if (!m) return null
  const changes: OfficeChange[] = []
  let before: string | undefined
  let after: string | undefined
  for (const l of rest) {
    if (l.startsWith('preview before: ')) before = l.slice('preview before: '.length)
    else if (l.startsWith('preview after: ')) after = l.slice('preview after: '.length)
    else if (l.includes('\t')) {
      const [where, b = '', a = ''] = l.split('\t')
      changes.push({ where, before: b, after: a.replace(/^\+(\d+) empty row\(s\)$/, 'вставлено строк: $1') })
    }
  }
  const out: OfficeDiff = { path: m[1], total: Number(m[2]), changes }
  if (before && after) out.previews = { before, after }
  return out
}

/**
 * Lines of a unified diff (what `approval_requested.details` holds for file writes), or null
 * when the text is not a diff (a shell command and its folder, for example).
 */
export function parseDiff(details: string | null | undefined): DiffLine[] | null {
  if (!details) return null
  const lines = details.replace(/\n$/, '').split('\n')
  if (!lines.some((l) => l.startsWith('@@') || l.startsWith('+++ ') || l.startsWith('--- '))) return null
  const out: DiffLine[] = []
  for (const l of lines) {
    if (l.startsWith('+++ ') || l.startsWith('--- ') || l.startsWith('@@')) continue
    if (l.startsWith('+')) out.push({ kind: 'add', text: l.slice(1) })
    else if (l.startsWith('-')) out.push({ kind: 'del', text: l.slice(1) })
    else out.push({ kind: 'ctx', text: l.startsWith(' ') ? l.slice(1) : l })
  }
  return out
}
