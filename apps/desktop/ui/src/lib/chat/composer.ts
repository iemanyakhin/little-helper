// Pure composer logic (composer-context): `/` command detection, `@` mention detection,
// menu items and keyboard movement. Tests in composer.test.ts.

import type { CommandInfo, ContextGroup, ContextItem, ToolInfo } from '@/lib/api'

/** The query of the `/` menu: the text starts with `/` and has no space yet. */
export function slashQuery(text: string): string | null {
  const m = /^\/(\S*)$/.exec(text)
  return m ? m[1] : null
}

/** A built-in `/command args` (any other `/word` is ordinary text). */
export function parseCommand(text: string, names: readonly string[]): { name: string; args: string } | null {
  const m = /^\s*\/(\S+)(?:\s+([\s\S]*))?$/.exec(text)
  if (!m || !names.includes(m[1])) return null
  return { name: m[1], args: (m[2] ?? '').trim() }
}

/** An `@query` right before the caret (at the start or after a space). */
export function mentionAt(text: string, caret: number): { start: number; query: string } | null {
  const before = text.slice(0, caret)
  const m = /(^|\s)@([^\s@]*)$/.exec(before)
  if (!m) return null
  return { start: before.length - m[2].length - 1, query: m[2] }
}

/** `text` without `[start, end)`, with a doubled space collapsed. */
export function cut(text: string, start: number, end: number): string {
  const out = text.slice(0, start) + text.slice(end)
  return out.replace(/ {2,}/g, ' ').replace(/^ /, '')
}

export type MenuItem =
  | { key: string; group: string; kind: 'command'; label: string; hint: string; command: CommandInfo }
  | { key: string; group: string; kind: 'tool'; label: string; hint: string; tool: ToolInfo }
  | { key: string; group: string; kind: 'context'; label: string; hint: string; item: ContextItem }

/** Items of the `/` menu: built-in commands by prefix, then tools by substring. */
export function slashItems(q: string, commands: CommandInfo[], tools: ToolInfo[], groups: { commands: string; tools: string }): MenuItem[] {
  const ql = q.toLowerCase()
  const cmds: MenuItem[] = commands
    .filter((c) => c.name.startsWith(ql))
    .map((c) => ({
      key: `cmd:${c.name}`,
      group: groups.commands,
      kind: 'command',
      label: `/${c.name}${c.args ? ` ${c.args}` : ''}`,
      hint: c.description,
      command: c,
    }))
  const tls: MenuItem[] = tools
    .filter((x) => x.name.toLowerCase().includes(ql))
    .slice(0, 12)
    .map((x) => ({
      key: `tool:${x.name}`,
      group: groups.tools,
      kind: 'tool',
      label: x.name,
      hint: firstSentence(x.description),
      tool: x,
    }))
  return [...cmds, ...tls]
}

/** Items of the `@` picker, in the daemon's group order. */
export function mentionItems(groups: ContextGroup[], kindLabel: (k: string) => string | undefined = () => undefined): MenuItem[] {
  return groups.flatMap((g) =>
    g.items.map(
      (it): MenuItem => ({
        key: `${it.kind}:${it.id}`,
        group: g.title,
        kind: 'context',
        label: it.title,
        hint: (it.kind === 'fact' && it.subtitle ? kindLabel(it.subtitle) : undefined) ?? it.subtitle ?? '',
        item: it,
      }),
    ),
  )
}

export function disabled(it: MenuItem): boolean {
  return it.kind === 'context' && Boolean(it.item.disabled)
}

/** The next enabled index from `from` in direction `dir` (wrapping); -1 when none. */
export function move(items: MenuItem[], from: number, dir: 1 | -1): number {
  const n = items.length
  for (let i = 1; i <= n; i++) {
    const j = (((from + dir * i) % n) + n) % n
    if (!disabled(items[j])) return j
  }
  return -1
}

function firstSentence(s: string): string {
  const m = /^(.{0,90}?[.!?])(\s|$)/.exec(s)
  return m ? m[1] : s.length > 90 ? `${s.slice(0, 89)}…` : s
}

/** A project by `/project <name>`: `-`/`none` unlinks; exact outcome, else a unique match. */
export function findProject<P extends { id: string; outcome: string }>(
  name: string,
  projects: P[],
): { project: P | null } | { error: 'none' | 'many' } {
  const s = name.trim().toLowerCase()
  if (!s || s === '-' || s === 'none') return { project: null }
  const exact = projects.find((p) => p.id === name.trim() || p.outcome.toLowerCase() === s)
  if (exact) return { project: exact }
  const hits = projects.filter((p) => p.outcome.toLowerCase().includes(s))
  if (hits.length === 1) return { project: hits[0] }
  return { error: hits.length ? 'many' : 'none' }
}

/**
 * What `/project <name>` links (#28), as the project picker orders it: a workspace project
 * (folder) first; a task project (outcome) only when no workspace project matches. `-`/`none`
 * unlinks both. `many` lists the names that match.
 */
export function findProjectTarget<W extends { id: string; name: string }, P extends { id: string; outcome: string }>(
  name: string,
  workspaces: W[],
  outcomes: P[],
): { none: true } | { workspace: W } | { outcome: P } | { error: 'none' } | { error: 'many'; names: string[] } {
  const s = name.trim().toLowerCase()
  if (!s || s === '-' || s === 'none') return { none: true }
  const pick = <T,>(items: T[], id: (x: T) => string, label: (x: T) => string) => {
    const exact = items.find((x) => id(x) === name.trim() || label(x).toLowerCase() === s)
    if (exact) return { hit: exact }
    const hits = items.filter((x) => label(x).toLowerCase().includes(s))
    return hits.length === 1 ? { hit: hits[0] } : { names: hits.map(label) }
  }
  const w = pick(workspaces, (x) => x.id, (x) => x.name)
  if ('hit' in w && w.hit) return { workspace: w.hit }
  if (w.names?.length) return { error: 'many', names: w.names }
  const o = pick(outcomes, (x) => x.id, (x) => x.outcome)
  if ('hit' in o && o.hit) return { outcome: o.hit }
  if (o.names?.length) return { error: 'many', names: o.names }
  return { error: 'none' }
}
