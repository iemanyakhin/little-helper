import { Lock } from 'lucide-react'
import { useEffect, useId, useMemo, useState, type KeyboardEvent } from 'react'
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/ui/dialog'
import { invoke } from '@/lib/api'
import { captureText } from '@/lib/capture'
import { commandScore, otherLayout } from '@/lib/fuzzy'
import { sr, type SearchAllGroup, type SearchAllItem } from '@/lib/search'
import type { Command } from '@/lib/types'
import { cn } from '@/lib/utils'
import { t } from '@/strings'
import { COMMANDS, GROUPS, PRODUCTIVITY_COMMANDS } from './commands'
import { useMode } from './mode'
import { navigate, type Route } from './route'

interface Props {
  open: boolean
  onOpenChange: (open: boolean) => void
  onRun: (cmd: Command) => void
  /** The productivity module is on (its screens are offered). */
  productivity?: boolean
}

/** One row of the palette. */
interface Row {
  key: string
  title: string
  subtitle?: string
  shortcut?: string
  private?: boolean
  run: () => void
}

interface Section {
  id: string
  title: string
  rows: Row[]
}

/** Wait after the last key before asking the daemon. */
const DEBOUNCE_MS = 120
/** Entities per group. */
const PER_GROUP = 5

/** Where a found item opens. */
export function routeOf(it: SearchAllItem): Route | null {
  switch (it.kind) {
    case 'person':
      return { page: 'person', personId: it.id }
    case 'fact':
      return { page: 'memory', factId: it.id }
    case 'thread':
      return { page: 'chat', threadId: it.id }
    case 'task':
    case 'project':
      return { page: 'actions' }
    case 'goal':
      return { page: 'goal', goalId: it.id }
    case 'workspace':
      return { page: 'project', workspaceId: it.id }
    default:
      return null
  }
}

interface Found {
  query: string
  /** The query actually searched (the other layout when the typed one found nothing). */
  used: string
  groups: SearchAllGroup[]
}

/** Results of `search_all` for `query` (and the query in the other layout when it found nothing). */
function useEntitySearch(query: string, enabled: boolean): Found | null {
  const [found, setFound] = useState<Found | null>(null)
  useEffect(() => {
    const q = query.trim()
    if (!enabled || Array.from(q).length < 2) return
    let live = true
    const timer = setTimeout(async () => {
      const ask = (s: string) => invoke('search_all', { query: s, limit: PER_GROUP }).then((r) => r.groups)
      try {
        let used = q
        let groups = await ask(q)
        const alt = otherLayout(q)
        if (!groups.length && alt && alt !== q) {
          groups = await ask(alt)
          used = alt
        }
        if (live) setFound({ query: q, used, groups })
      } catch {
        // an older service without /v1/search/all: commands and documents only
        if (live) setFound({ query: q, used: q, groups: [] })
      }
    }, DEBOUNCE_MS)
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [query, enabled])
  return found && found.query === query.trim() ? found : null
}

/**
 * ⌘K: one search over people, memory, conversations, tasks, goals, projects, documents and
 * commands (change unified-command-search). Matches by word starts only, in either keyboard
 * layout; keyboard-first (↑ ↓ Enter, Esc). A plain ARIA combobox + listbox whose
 * `aria-activedescendant` always names a rendered option (P0-7: the cmdk version pointed at
 * ids that did not exist, axe `aria-valid-attr-value`).
 */
export function CommandPalette({ open, onOpenChange, onRun, productivity = true }: Props) {
  const [mode] = useMode()
  const [query, setQuery] = useState('')
  const [active, setActive] = useState(0)
  const q = query.trim()
  const base = 'pal' + useId().replace(/[^a-zA-Z0-9_-]/g, '')
  const listId = `${base}-list`
  // a closed palette starts empty next time (however it was closed)
  const [wasOpen, setWasOpen] = useState(open)
  if (open !== wasOpen) {
    setWasOpen(open)
    if (!open) {
      setQuery('')
      setActive(0)
    }
  }
  const found = useEntitySearch(query, open)

  const sections = useMemo<Section[]>(() => {
    const close = (f: () => void) => () => {
      onOpenChange(false)
      f()
    }
    const cmdRow = (c: Command): Row => ({
      key: `cmd-${c.id}`,
      title: c.title,
      shortcut: c.id === 'view.mode' ? (mode === 'extended' ? t.modeExtended : t.modeSimple) : c.shortcut,
      run: close(() => onRun(c)),
    })
    const commands = COMMANDS.filter((c) => productivity || !PRODUCTIVITY_COMMANDS.includes(c.id))
    if (!q) {
      return GROUPS.map((g) => ({ id: `g-${g}`, title: g, rows: commands.filter((c) => c.group === g).map(cmdRow) })).filter(
        (s) => s.rows.length > 0,
      )
    }
    const out: Section[] = []
    for (const g of found?.groups ?? []) {
      out.push({
        id: `e-${g.id}`,
        title: g.total > g.items.length ? `${g.title} · ещё ${g.total - g.items.length}` : g.title,
        rows: g.items.map((it) => ({
          key: `e-${g.id}-${it.id}`,
          title: it.title,
          subtitle: it.subtitle ?? undefined,
          private: it.private,
          run: close(() => {
            const r = routeOf(it)
            if (r) navigate(r)
            else if (it.kind === 'document')
              invoke('search_open', { path: it.id, reveal: false }).catch(() => navigate({ page: 'search', query: q }))
          }),
        })),
      })
    }
    const matched = commands
      .map((c) => ({ c, s: commandScore(c.title, c.keywords, q) }))
      .filter((x) => x.s > 0)
      .sort((a, b) => b.s - a.s)
      .map((x) => cmdRow(x.c))
    if (matched.length) out.push({ id: 'commands', title: t.paletteCommands, rows: matched })
    if (Array.from(q).length >= 2) {
      // the typed words go to the document search (spec: desktop-search)
      const docs: Command = { id: 'search.docs', title: sr.paletteItem(q), group: sr.nav, keywords: [q] }
      out.push({
        id: 'actions',
        title: t.paletteActions,
        rows: [
          { key: 'search-docs', title: docs.title, shortcut: '↵', run: close(() => onRun(docs)) },
          // «Записать: …» (quick-capture-field): the typed text goes to the Inbox as is
          { key: 'capture', title: t.captureRow(q), run: close(() => void captureText(q)) },
        ],
      })
    }
    return out
  }, [q, found, mode, productivity, onRun, onOpenChange])

  const rows = sections.flatMap((s) => s.rows)
  const current = rows.length ? Math.min(active, rows.length - 1) : -1
  const optionId = (i: number) => `${base}-o${i}`

  useEffect(() => {
    if (current >= 0) document.getElementById(`${base}-o${current}`)?.scrollIntoView?.({ block: 'nearest' })
  }, [current, base])

  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (!rows.length) return
    if (e.key === 'ArrowDown') {
      e.preventDefault()
      setActive((current + 1) % rows.length)
    } else if (e.key === 'ArrowUp') {
      e.preventDefault()
      setActive((current - 1 + rows.length) % rows.length)
    } else if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
      e.preventDefault()
      rows[current]?.run()
    }
  }

  // index of each section's first row in `rows`
  const starts = sections.reduce<number[]>((acc, _s, k) => [...acc, k ? acc[k - 1] + sections[k - 1].rows.length : 0], [])
  const layoutNote = found && found.used !== found.query ? t.paletteLayout(found.used) : null
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        showCloseButton={false}
        overlayClassName="bg-transparent"
        className="top-[18%] translate-y-0 gap-0 overflow-hidden p-0 sm:max-w-[560px]"
      >
        <DialogTitle className="sr-only">{t.paletteTitle}</DialogTitle>
        <DialogDescription className="sr-only">{t.paletteDescription}</DialogDescription>
        <div className="flex h-11 items-center gap-2 border-b border-line px-3">
          <input
            role="combobox"
            aria-label={t.paletteTitle}
            aria-expanded={rows.length > 0}
            aria-controls={listId}
            aria-autocomplete="list"
            aria-activedescendant={current >= 0 ? optionId(current) : undefined}
            autoComplete="off"
            spellCheck={false}
            className="h-full w-full bg-transparent text-body-lg outline-none placeholder:text-fg-3"
            placeholder={t.palettePlaceholder}
            value={query}
            onChange={(e) => {
              setQuery(e.target.value)
              setActive(0)
            }}
            onKeyDown={onKeyDown}
          />
        </div>
        {layoutNote && <p className="m-0 px-3 pt-2 text-caption text-fg-2">{layoutNote}</p>}
        <div id={listId} role="listbox" aria-label={t.paletteResults} className="max-h-[360px] overflow-y-auto p-1">
          {sections.map((s, k) => (
            <div key={s.id} role="group" aria-labelledby={`${base}-${s.id}`}>
              <div id={`${base}-${s.id}`} className="px-2 pt-2 pb-1 text-caption text-fg-2">
                {s.title}
              </div>
              {s.rows.map((r, j) => {
                const i = starts[k] + j
                return (
                  <div
                    key={r.key}
                    id={optionId(i)}
                    role="option"
                    aria-selected={i === current}
                    data-selected={i === current}
                    className={cn(
                      'flex h-(--lh-size-row) cursor-default items-center gap-2 rounded-sm px-2 select-none',
                      i === current && 'bg-selected',
                    )}
                    onMouseMove={() => i !== current && setActive(i)}
                    onClick={r.run}
                  >
                    <span className="min-w-0 shrink-0 truncate">{r.title}</span>
                    {r.private && <Lock className="size-3.5 shrink-0 text-fg-2" aria-label={t.palettePrivate} role="img" />}
                    {r.subtitle && <span className="min-w-0 flex-1 truncate text-small text-fg-2">{r.subtitle}</span>}
                    {r.shortcut && <span className="ml-auto shrink-0 text-caption text-fg-2">{r.shortcut}</span>}
                  </div>
                )
              })}
            </div>
          ))}
        </div>
        {!rows.length && (
          <p className="m-0 px-3 py-6 text-center text-fg-2" role="status">
            {q ? t.paletteNothing(q) : t.paletteEmpty}
          </p>
        )}
      </DialogContent>
    </Dialog>
  )
}
