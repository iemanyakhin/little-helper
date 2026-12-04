import { Folder, MessageSquare } from 'lucide-react'
import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from 'react'
import { Icon } from '@/components/lh/icons'
import { VoiceInput } from '@/components/lh/voice-input'
import { Button } from '@/components/ui/button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { invoke, type ComposerCommands, type ContextRef, type Project } from '@/lib/api'
import * as c from '@/lib/chat/composer'
import { ch } from '@/lib/chat/threads'
import { cn } from '@/lib/utils'
import { pj, type Workspace } from '@/lib/workspaces'
import { t } from '@/strings'
import { toolName } from '@/lib/tools'
import { insertDictation } from '@/lib/voice'

/** What the composer sends: text plus the chips (composer-context). */
export interface Outgoing {
  text: string
  toolHint: string | null
  refs: ContextRef[]
  /** GTD contexts picked in the `@` menu (a filter for `/now`). */
  contexts: string[]
}

export interface Chip {
  kind: string
  id: string
  title: string
}

interface Props {
  threadId: string | null
  /** The model the message goes to (private facts are disabled for cloud models). */
  model: string | null
  /** Built-in commands and tools (null while loading). */
  catalog: ComposerCommands | null
  disabled?: boolean
  /** Send a message; false keeps the text and chips (it failed). */
  onSend(o: Outgoing): Promise<boolean>
  /** Run a built-in command; resolves when done. */
  onCommand(name: string, args: string, o: Outgoing): Promise<void>
  onEscape?(): void
  /**
   * The bar under the text (model picker, project chip, send button); a function gets the
   * microphone button (voice input) to place in it.
   */
  bar: ReactNode | ((voice: ReactNode) => ReactNode)
  /** The project of the thread: its privacy applies to voice recognition. */
  workspaceId?: string | null
}

const MENTION_DEBOUNCE_MS = 120

/**
 * The chat composer with the `/` command menu and the `@` context picker (composer-context).
 * The textarea is a combobox (WAI-ARIA 1.2): the list stays in the DOM order of the daemon's
 * groups, ↑/↓ move, Enter/Tab choose, Esc closes; disabled items (private facts for a cloud
 * model) are skipped and explain themselves with a lock and a tooltip.
 */
export function Composer({ threadId, model, catalog, disabled, onSend, onCommand, onEscape, bar, workspaceId }: Props) {
  const [text, setText] = useState('')
  const [caret, setCaret] = useState(0)
  const [toolHint, setToolHint] = useState<string | null>(null)
  const [chips, setChips] = useState<Chip[]>([])
  const [sel, setSel] = useState<{ key: string | null; i: number }>({ key: null, i: 0 })
  /** Where to put the caret after an edit (focus happens in an effect). */
  const [focusReq, setFocusReq] = useState<{ pos: number } | null>(null)
  const [dismissed, setDismissed] = useState<string | null>(null)
  const [found, setFound] = useState<{ q: string; items: c.MenuItem[] } | null>(null)
  const [busy, setBusy] = useState(false)
  const input = useRef<HTMLTextAreaElement>(null)
  const listId = useId()

  const names = catalog?.commands.map((x) => x.name) ?? []
  const slash = c.slashQuery(text)
  const mention = slash === null ? c.mentionAt(text, caret) : null

  // `@` search through the daemon (debounced); stale answers are dropped.
  const mq = mention?.query ?? null
  useEffect(() => {
    if (mq === null) return
    let live = true
    const timer = setTimeout(() => {
      invoke('composer_context', { q: mq, model, threadId })
        .then((r) => live && setFound({ q: mq, items: c.mentionItems(r.groups, (k) => (t.kind as Record<string, string>)[k]) }))
        .catch(() => live && setFound({ q: mq, items: [] }))
    }, MENTION_DEBOUNCE_MS)
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [mq, model, threadId])

  const items: c.MenuItem[] =
    slash !== null && catalog
      ? c.slashItems(slash, catalog.commands, catalog.tools, { commands: t.composerMenuCommands, tools: t.composerMenuTools })
      : mention && found && found.q === mention.query
        ? found.items
        : []
  const menuKey = slash !== null ? `/${slash}` : mention ? `@${mention.start}:${mention.query}` : null
  const open = menuKey !== null && dismissed !== menuKey && (slash !== null ? catalog !== null : found !== null)
  const active = sel.key === menuKey ? sel.i : 0
  const setActive = (i: number) => setSel({ key: menuKey, i })
  const current = open && items.length ? (c.disabled(items[active] ?? items[0]) ? c.move(items, active, 1) : Math.min(active, items.length - 1)) : -1

  useEffect(() => {
    const el = input.current
    if (!el || !focusReq) return
    el.focus()
    el.setSelectionRange(focusReq.pos, focusReq.pos)
  }, [focusReq])

  const edit = (v: string, pos = v.length) => {
    setText(v)
    setCaret(pos)
    setFocusReq({ pos })
  }

  const choose = (it: c.MenuItem) => {
    if (c.disabled(it)) return
    if (it.kind === 'command') {
      edit(`/${it.command.name} `)
    } else if (it.kind === 'tool') {
      setToolHint(it.tool.name)
      edit('')
    } else {
      const m = c.mentionAt(text, caret)
      const rest = m ? c.cut(text, m.start, caret) : text
      const at = m ? Math.min(m.start, rest.length) : rest.length
      if (!chips.some((x) => x.kind === it.item.kind && x.id === it.item.id)) {
        setChips((cs) => [...cs, { kind: it.item.kind, id: it.item.id, title: it.item.title }])
      }
      edit(rest, at)
    }
  }

  const outgoing = (body: string): Outgoing => ({
    text: body,
    toolHint,
    refs: chips.filter((x) => x.kind !== 'gtd_context').map(({ kind, id }) => ({ kind, id })),
    contexts: chips.filter((x) => x.kind === 'gtd_context').map((x) => x.id),
  })

  const submit = async (override?: string) => {
    const body = (override ?? text).trim()
    if (!body || busy || disabled) return
    setBusy(true)
    try {
      const cmd = c.parseCommand(body, names)
      if (cmd) {
        await onCommand(cmd.name, cmd.args, outgoing(body))
        edit('')
        setChips((cs) => cs.filter((x) => x.kind !== 'gtd_context'))
        return
      }
      if (await onSend(outgoing(body))) {
        edit('')
        setToolHint(null)
        setChips([])
      }
    } finally {
      setBusy(false)
    }
  }

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.nativeEvent.isComposing) return
    if (open) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault()
        if (items.length) setActive(c.move(items, current < 0 ? (e.key === 'ArrowDown' ? -1 : 0) : current, e.key === 'ArrowDown' ? 1 : -1))
        return
      }
      if ((e.key === 'Enter' || e.key === 'Tab') && !e.shiftKey && current >= 0) {
        e.preventDefault()
        choose(items[current])
        return
      }
      if (e.key === 'Escape') {
        e.preventDefault()
        setDismissed(menuKey)
        return
      }
    }
    if (e.key === 'Escape' && onEscape) {
      e.preventDefault()
      onEscape()
      return
    }
    if (e.key === 'Backspace' && text === '' && (chips.length || toolHint)) {
      e.preventDefault()
      if (chips.length) setChips((cs) => cs.slice(0, -1))
      else setToolHint(null)
      return
    }
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault()
      void submit()
    }
  }

  // dictated text goes in at the caret; the user sends it (change add-voice-input), or it is
  // sent at once with «Отправлять сразу» (change simplify-voice-ux)
  const dictated = (said: string) => insertDictation(text, input.current?.selectionStart ?? caret, said)
  const voice = (
    <VoiceInput
      field={input}
      workspaceId={workspaceId}
      onText={(said) => {
        const r = dictated(said)
        edit(r.value, r.caret)
      }}
      onSend={(said) => {
        const r = dictated(said)
        edit(r.value, r.caret)
        void submit(r.value)
      }}
    />
  )

  const optionId = (i: number) => `${listId}-o${i}`
  const groups: { title: string; start: number; items: c.MenuItem[] }[] = []
  items.forEach((it, i) => {
    const g = groups.at(-1)
    if (g && g.title === it.group) g.items.push(it)
    else groups.push({ title: it.group, start: i, items: [it] })
  })

  return (
    <form
      className="composer relative"
      onSubmit={(e) => {
        e.preventDefault()
        void submit()
      }}
    >
      {open && (
        <div
          id={listId}
          role="listbox"
          aria-label={t.composerMenuLabel}
          className="composer-menu"
          data-testid="composer-menu"
          onMouseDown={(e) => e.preventDefault()}
        >
          {items.length === 0 ? (
            <p className="composer-menu-empty">{t.composerNoMatches}</p>
          ) : (
            groups.map((g) => (
              <div key={g.title} role="group" aria-labelledby={`${listId}-g${g.start}`}>
                <div id={`${listId}-g${g.start}`} className="composer-menu-group" role="presentation">
                  {g.title}
                </div>
                {g.items.map((it, k) => {
                  const i = g.start + k
                  const off = c.disabled(it)
                  const reason = it.kind === 'context' ? it.item.reason : undefined
                  return (
                    <div
                      key={it.key}
                      id={optionId(i)}
                      role="option"
                      aria-selected={i === current}
                      aria-disabled={off || undefined}
                      title={reason}
                      data-kind={it.kind === 'context' ? it.item.kind : it.kind}
                      className={cn('composer-option', i === current && 'is-active', off && 'is-disabled')}
                      onMouseEnter={() => !off && setActive(i)}
                      onClick={() => choose(it)}
                    >
                      <span className="composer-option-label">
                        {it.kind === 'context' && it.item.private && <Icon name="lock" size={12} aria-label={t.composerPrivate} />}
                        {it.label}
                      </span>
                      {(reason || it.hint) && <span className="composer-option-hint">{reason ?? it.hint}</span>}
                    </div>
                  )
                })}
              </div>
            ))
          )}
        </div>
      )}
      {(chips.length > 0 || toolHint) && (
        <ul className="composer-chips" aria-label={t.composerChipsLabel}>
          {toolHint && (
            <ChipView label={t.composerToolChip(toolName(toolHint))} kind="tool" onRemove={() => setToolHint(null)} />
          )}
          {chips.map((x) => (
            <ChipView
              key={`${x.kind}:${x.id}`}
              kind={x.kind}
              label={x.kind === 'gtd_context' ? t.composerContextChip(x.title) : x.title}
              onRemove={() => setChips((cs) => cs.filter((y) => y !== x))}
            />
          ))}
        </ul>
      )}
      <textarea
        ref={input}
        role="combobox"
        aria-label={t.composerLabel}
        aria-expanded={open}
        aria-controls={open ? listId : undefined}
        aria-autocomplete="list"
        aria-activedescendant={open && current >= 0 ? optionId(current) : undefined}
        placeholder={t.composerPlaceholder}
        value={text}
        onChange={(e) => {
          setText(e.target.value)
          setCaret(e.target.selectionStart ?? e.target.value.length)
          setDismissed(null)
        }}
        onSelect={(e) => setCaret(e.currentTarget.selectionStart ?? 0)}
        onKeyDown={onKeyDown}
        rows={2}
        autoFocus
      />
      {typeof bar === 'function' ? (
        bar(voice)
      ) : (
        <>
          <div className="composer-voice">{voice}</div>
          {bar}
        </>
      )}
    </form>
  )
}

function ChipView({ label, kind, onRemove }: { label: string; kind: string; onRemove(): void }) {
  return (
    <li className="composer-chip" data-kind={kind}>
      <span className="truncate">{label}</span>
      <button type="button" aria-label={t.composerRemove(label)} onClick={onRemove}>
        <Icon name="close" size={10} />
      </button>
    </li>
  )
}

/** A thread's project choice: `undefined` keeps that part as it is, `null` clears it. */
export interface ProjectChoice {
  workspace?: { id: string; name: string } | null
  outcome?: { id: string; outcome: string } | null
}

/** Picker groups: workspace projects with their linked outcomes, then unlinked outcomes. */
interface PickerData {
  workspaces: { id: string; name: string; outcomes: Project[] }[]
  outcomes: Project[]
}

/** Workspace projects whose linked outcomes the picker reads (one `workspace_get` each). */
const PICKER_DETAILS = 8

async function loadPicker(withOutcomes: boolean): Promise<PickerData> {
  const [ws, all] = await Promise.all([
    invoke('workspaces_list').catch(() => [] as Workspace[]),
    withOutcomes ? invoke('projects_list').catch(() => [] as Project[]) : Promise.resolve([] as Project[]),
  ])
  const details = await Promise.all(
    ws.slice(0, PICKER_DETAILS).map((w) =>
      withOutcomes ? invoke('workspace_get', { id: w.id }).catch(() => null) : Promise.resolve(null),
    ),
  )
  const linked = new Set<string>()
  const workspaces = ws.map((w, i) => {
    const outcomes = details[i]?.outcomes.map((o) => o.project) ?? []
    for (const o of outcomes) linked.add(o.id)
    return { id: w.id, name: w.name, outcomes }
  })
  return { workspaces, outcomes: all.filter((p) => !linked.has(p.id)) }
}

/** Label of the composer's project chip: the workspace project, its outcome, or both. */
export function choiceLabel(c: ProjectChoice | null): string | null {
  const parts = [c?.workspace?.name, c?.outcome?.outcome].filter(Boolean)
  return parts.length ? parts.join(' · ') : null
}

/**
 * The project chip in the chat header (spec: workspace-links, "Thread linked to a project";
 * nav-v2: the only project picker of a chat): none by default; the picker lists workspace
 * projects («Проекты», each with its linked outcomes), then outcomes linked to no project
 * («Результаты»).
 */
export function ProjectPicker({
  current,
  outcomes,
  onPick,
  chip = false,
}: {
  /** The header chip look (folder or chat icon, «Без проекта»). */
  chip?: boolean
  current: ProjectChoice | null
  /** Task projects exist (the productivity module is on). */
  outcomes: boolean
  onPick(p: ProjectChoice): void
}) {
  const [open, setOpen] = useState(false)
  const [data, setData] = useState<PickerData | null>(null)
  const gid = useId()
  useEffect(() => {
    if (!open) return
    let live = true
    loadPicker(outcomes).then((d) => live && setData(d))
    return () => {
      live = false
    }
  }, [open, outcomes])
  const label = choiceLabel(current)
  const pick = (p: ProjectChoice) => {
    setOpen(false)
    onPick(p)
  }
  const item = (key: string, text: string, selected: boolean, p: ProjectChoice, nested = false) => (
    <li key={key}>
      <button
        type="button"
        aria-current={selected || undefined}
        className={cn('nav-item h-auto w-full py-1', nested && 'pl-6')}
        onClick={() => pick(p)}
      >
        <span className="label">{text}</span>
      </button>
    </li>
  )
  const empty = data && !data.workspaces.length && !data.outcomes.length
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        {chip ? (
          <button type="button" className="proj-chip" title={ch.chipTitle} aria-label={`${ch.chipMenu}: ${label ?? ch.noProject}`}>
            {current?.workspace || current?.outcome ? <Folder aria-hidden /> : <MessageSquare aria-hidden />}
            {label ?? ch.noProject}
            <span aria-hidden>▾</span>
          </button>
        ) : (
          <Button type="button" variant="ghost" size="sm" className="composer-project" aria-label={`${t.projectLabel(label)}. ${t.projectPick}`}>
            <Icon name="folder" size={13} />
            <span className="truncate">{label ?? t.projectNone}</span>
          </Button>
        )}
      </PopoverTrigger>
      <PopoverContent align="start" className="w-72 p-1">
        <ul aria-label={t.projectPick} className="m-0 flex max-h-72 list-none flex-col gap-px overflow-auto p-0">
          {item('none', t.projectNone, !label, { workspace: null, outcome: null })}
          {empty && <li className="px-2 py-1.5 text-small text-fg-2">{t.projectNoProjects}</li>}
          {data && data.workspaces.length > 0 && (
            <li>
              <span className="block px-2 pt-2 pb-1 text-caption text-fg-2" id={`${gid}-ws`}>
                {pj.pickerProjects}
              </span>
              <ul aria-labelledby={`${gid}-ws`} className="m-0 flex list-none flex-col gap-px p-0">
                {data.workspaces.flatMap((w) => [
                  item(w.id, w.name, current?.workspace?.id === w.id && !current?.outcome, {
                    workspace: { id: w.id, name: w.name },
                    outcome: null,
                  }),
                  ...w.outcomes.map((o) =>
                    item(
                      `${w.id}/${o.id}`,
                      o.outcome,
                      current?.outcome?.id === o.id,
                      { workspace: { id: w.id, name: w.name }, outcome: { id: o.id, outcome: o.outcome } },
                      true,
                    ),
                  ),
                ])}
              </ul>
            </li>
          )}
          {data && data.outcomes.length > 0 && (
            <li>
              <span className="block px-2 pt-2 pb-1 text-caption text-fg-2" id={`${gid}-out`}>
                {pj.pickerOutcomes}
              </span>
              <ul aria-labelledby={`${gid}-out`} className="m-0 flex list-none flex-col gap-px p-0">
                {data.outcomes.map((o) =>
                  item(o.id, o.outcome, current?.outcome?.id === o.id, { outcome: { id: o.id, outcome: o.outcome } }),
                )}
              </ul>
            </li>
          )}
        </ul>
      </PopoverContent>
    </Popover>
  )
}
