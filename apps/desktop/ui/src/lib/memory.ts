// Memory screen state and actions, ported from `public/legacy/memory.js` (pure: no DOM;
// tests in memory.test.ts). `invoke` is the app command call.

import type { FactUpdate, Invoke, MemoryCandidate, MemoryFact } from '@/lib/api'
import { shortDate } from '@/lib/chat/format'
import { t } from '@/strings'

/** Fact kinds in display order. */
export const KINDS = ['preference', 'fact', 'person', 'rule', 'other'] as const

export const kindLabel = (k: string) => (t.kind as Record<string, string>)[k] ?? k

type Sourced = { source?: MemoryFact['source'] } | null | undefined

/** Facts matching the search text (case-insensitive, also in entities) and kind ("" = all). */
export function filterFacts<F extends Pick<MemoryFact, 'text' | 'kind'> & { entities?: string[] }>(
  facts: F[],
  { text = '', kind = '' }: { text?: string; kind?: string } = {},
): F[] {
  const q = text.trim().toLocaleLowerCase()
  return facts.filter((f) => {
    if (kind && f.kind !== kind) return false
    if (!q) return true
    return f.text.toLocaleLowerCase().includes(q) || (f.entities ?? []).some((e) => e.toLocaleLowerCase().includes(q))
  })
}

/** Where a fact or candidate came from: `{threadId, seq}` for a thread, null otherwise. */
export function sourceOf(item: Sourced): { threadId: string; seq: number } | null {
  const s = item?.source
  return s && s.type === 'thread' ? { threadId: s.thread_id, seq: s.seq } : null
}

/** Name of the MCP client that proposed a candidate (spec: memory-mcp-server), or null. */
export function mcpClientOf(item: Sourced): string | null {
  const s = item?.source
  return s && s.type === 'mcp' ? s.client : null
}

/** Validity period of one version: "01.11.2026 – 20.11.2026" or "с 20.11.2026". */
export function validity(f: Pick<MemoryFact, 'valid_from' | 'valid_to'>): string {
  return f.valid_to ? `${shortDate(f.valid_from)} – ${shortDate(f.valid_to)}` : `${t.memorySince} ${shortDate(f.valid_from)}`
}

/** The «Использованы факты (N)» line. */
export const usedFactsLabel = (ids: string[]) => `${t.usedFacts} (${ids.length})`

export interface ResolvedFact {
  id: string
  text: string | null
  current: boolean
  missing: boolean
}

/**
 * Texts of facts used by an answer, resolved lazily (on expand) through `memory_get`, in the
 * given order; an erased fact is `missing`.
 */
export function resolveFacts(ids: string[], invoke: Invoke): Promise<ResolvedFact[]> {
  return Promise.all(
    ids.map(async (id) => {
      try {
        const d = await invoke('memory_get', { id })
        return { id, text: d.fact.text, current: !d.fact.valid_to, missing: false }
      } catch {
        return { id, text: null, current: false, missing: true }
      }
    }),
  )
}

/** What the `memory_remember` approval card shows: the fact text and its kind label. */
export function rememberCard(args: unknown): { text: string; kind: string } {
  const a = (args ?? {}) as { text?: unknown; kind?: unknown }
  const kind = typeof a.kind === 'string' && a.kind ? a.kind : 'fact'
  return { text: String(a.text ?? ''), kind: kindLabel(kind) }
}

/** Memory screen controller (data and actions; the page re-renders after each). */
export function createMemory(invoke: Invoke, { openThread }: { openThread?: (id: string, seq: number) => void } = {}) {
  const m = {
    facts: [] as MemoryFact[],
    candidates: [] as MemoryCandidate[],
    query: { text: '', kind: '' },
    /** History by fact id (oldest first), loaded on demand. */
    history: {} as Record<string, MemoryFact[]>,

    async load() {
      ;[m.facts, m.candidates] = await Promise.all([invoke('memory_list'), invoke('memory_candidates')])
      return m
    },

    async refreshCandidates() {
      m.candidates = await invoke('memory_candidates')
      return m.candidates.length
    },

    /** Facts shown with the current search and filter. */
    visible: () => filterFacts(m.facts, m.query),

    pendingCount: () => m.candidates.length,

    async showHistory(id: string) {
      const d = await invoke('memory_get', { id })
      m.history[id] = d.history
      return d.history
    },

    /** Edit text or kind: the list shows the new version; its history has the old one. */
    async edit(id: string, { text, kind }: { text?: string; kind?: string } = {}) {
      const update: FactUpdate = {}
      if (text !== undefined) update.text = text
      if (kind !== undefined) update.kind = kind
      const f = await invoke('memory_update', { id, update })
      delete m.history[id]
      await m.reload()
      await m.showHistory(f.id)
      return f
    },

    async setPinned(id: string, pinned: boolean) {
      const f = await invoke('memory_update', { id, update: { pinned } })
      replace(id, f)
      return f
    },

    async setPrivate(id: string, priv: boolean) {
      const f = await invoke('memory_update', { id, update: { private: priv } })
      replace(id, f)
      return f
    },

    async forget(id: string) {
      await invoke('memory_forget', { id })
      m.facts = m.facts.filter((f) => f.id !== id)
    },

    /** Erase for good; the page calls this only after the confirmation dialog. */
    async erase(id: string) {
      await invoke('memory_erase', { id })
      m.facts = m.facts.filter((f) => f.id !== id)
      delete m.history[id]
    },

    /** Accept a candidate (text editable before accepting). */
    async accept(candidateId: string, text?: string) {
      const c = m.candidates.find((x) => x.id === candidateId)
      const edited = text !== undefined && text.trim() && text.trim() !== c?.text ? text.trim() : null
      const f = await invoke('memory_accept', { id: candidateId, text: edited })
      await m.load()
      return f
    },

    async reject(candidateId: string) {
      await invoke('memory_reject', { id: candidateId })
      m.candidates = m.candidates.filter((x) => x.id !== candidateId)
    },

    /** Open the source thread of a fact or candidate in the chat; false when there is none. */
    openSource(item: Sourced) {
      const s = sourceOf(item)
      if (!s || !openThread) return false
      openThread(s.threadId, s.seq)
      return true
    },

    async reload() {
      m.facts = await invoke('memory_list')
    },
  }

  function replace(id: string, f: MemoryFact) {
    m.facts = m.facts.map((x) => (x.id === id ? f : x))
  }

  return m
}

export type MemoryController = ReturnType<typeof createMemory>
