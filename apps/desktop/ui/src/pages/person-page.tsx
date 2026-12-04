import { ChevronLeft, MoreHorizontal } from 'lucide-react'
import { useCallback, useId, useState, type FormEvent } from 'react'
import { href, navigate } from '@/app/route'
import { Icon } from '@/components/lh/icons'
import { ErrorLine, Section, useLoad } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { Switch } from '@/components/ui/switch'
import { Textarea } from '@/components/ui/textarea'
import { toast } from '@/components/ui/toast'
import { invoke } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import {
  dateText,
  factSourceText,
  INTERACTION_KINDS,
  interactionSourceText,
  lastContactText,
  meetingText,
  pe,
  whenFields,
  type AliasChange,
  type PersonDetail,
} from '@/lib/people'
import { PrepCard } from './person-prep'
import { UNDO_MS } from './chat-threads'
import { ch } from '@/lib/chat/threads'
import { t } from '@/strings'
import { usePeopleChanges } from './people-page'

/**
 * A person page (spec: desktop-people; change people-ux-p1): read first — header with the
 * daemon's last contact and contact count, «Подготовиться к встрече», facts with sources, the
 * interactions timeline, open waiting items, upcoming meetings. Input only by button:
 * «Записать встречу или разговор», «+ Факт», and «…» → «Изменить» (names, emails, private,
 * split, delete records) and «Объединить с…». Reloads on `people-changed`.
 */
export function PersonPage({ id }: { id: string }) {
  const { data: d, setData, error, reload } = useLoad(() => invoke('person_get', { id }), id)
  const [problem, setProblem] = useState<string | null>(null)
  const [merging, setMerging] = useState(false)
  const [editing, setEditing] = useState(false)
  const [recording, setRecording] = useState(false)
  const [noting, setNoting] = useState(false)
  const [prep, setPrep] = useState(false)
  const [removing, setRemoving] = useState(false)
  const onChange = useCallback(() => reload(), [reload])
  usePeopleChanges(onChange)

  /** Run a change that returns the page; errors show under the header. */
  const change = async (f: () => Promise<PersonDetail>, done?: string) => {
    setProblem(null)
    try {
      setData(await f())
      if (done) toast({ title: done, variant: 'success' })
    } catch (x) {
      setProblem(commandError(x))
    }
  }
  /** Run a change that returns something else, then reload the page. */
  const act = async (f: () => Promise<unknown>, done?: string) => {
    setProblem(null)
    try {
      await f()
      if (done) toast({ title: done, variant: 'success' })
      setData(await invoke('person_get', { id }))
    } catch (x) {
      setProblem(commandError(x))
      throw x
    }
  }

  /** «Удалить»: leave for the list with «Отменить» in the toast (restore within 7 days). */
  const remove = async () => {
    if (!d) return
    const name = d.person.name
    setProblem(null)
    try {
      const r = await invoke('person_delete', { id: d.person.id })
      setRemoving(false)
      navigate({ page: 'people' })
      toast({
        title: pe.removed(name),
        description: pe.removedDetail(r.facts),
        duration: UNDO_MS,
        action: {
          label: ch.undo,
          onClick: () =>
            void invoke('person_restore', { id: r.id }).then(
              () => {
                toast({ title: pe.restored(name), variant: 'success' })
                navigate({ page: 'person', personId: r.id })
              },
              (x: unknown) => toast({ title: commandError(x), variant: 'danger' }),
            ),
        },
      })
    } catch (x) {
      setRemoving(false)
      setProblem(commandError(x))
    }
  }

  const back = (
    <Button variant="ghost" size="sm" className="-ml-2" onClick={() => navigate({ page: 'people' })}>
      <ChevronLeft aria-hidden className="size-3.5" strokeWidth={1.5} />
      {pe.back2}
    </Button>
  )
  if (!d)
    return (
      <div className="screen center">
        {back}
        {error ? <ErrorLine text={error} /> : <p className="text-fg-2">…</p>}
      </div>
    )
  const p = d.person
  const pid = p.id
  const aliases = (c: AliasChange) => change(() => invoke('person_aliases', { id: pid, change: c }))

  return (
    <div className="screen center">
      {back}
      <div className="screen-head mt-3">
        <div className="min-w-0">
          <h1 className="t-title flex items-center gap-2">
            {p.name}
            {p.private && <Icon name="lock" size={14} className="text-fg-2" role="img" aria-hidden={false} aria-label={pe.privateHint} />}
          </h1>
          {p.aliases.length > 0 && <p className="lead">{p.aliases.join(', ')}</p>}
          <div className="mt-2 flex flex-wrap items-center gap-2 text-small text-fg-2" data-testid="person-stats">
            {p.kind !== 'person' && <Badge variant="outline">{pe.kind[p.kind] ?? p.kind}</Badge>}
            <span>{lastContactText(p)}</span>
            <span aria-hidden>·</span>
            <span className="tabular">{pe.contacts(p.contact_count)}</span>
            {p.open_waiting > 0 && <Badge variant="warning">{pe.waiting(p.open_waiting)}</Badge>}
          </div>
        </div>
        <div className="btn-row">
          {p.kind === 'person' && (
            <Button variant="primary" aria-expanded={prep} onClick={() => setPrep(true)}>
              {pe.prepare}
            </Button>
          )}
          <Button aria-expanded={recording} onClick={() => setRecording((r) => !r)}>
            {pe.addInteraction}
          </Button>
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button variant="ghost" size="icon" aria-label={pe.more}>
                <MoreHorizontal aria-hidden className="size-4" strokeWidth={1.5} />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent>
              <DropdownMenuItem onSelect={() => setEditing((e) => !e)}>{editing ? pe.editDone : pe.edit}</DropdownMenuItem>
              <DropdownMenuItem onSelect={() => setMerging(true)}>{pe.merge}</DropdownMenuItem>
              <DropdownMenuItem variant="danger" onSelect={() => setRemoving(true)}>
                {pe.remove}
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </div>
      {problem && <ErrorLine text={problem} />}
      <div className="flex flex-col gap-4">
        {prep && <PrepCard id={pid} name={p.name} onClose={() => setPrep(false)} />}
        {recording && (
          <InteractionForm
            onAdd={async (r) => {
              await act(() => invoke('interaction_add', { request: { ...r, people: [pid] } }), pe.interactionAdded)
              setRecording(false)
            }}
          />
        )}
        {editing && (
        <Section first title={pe.names}>
          <label className="mb-3 flex items-center gap-2 text-small">
            <Switch checked={p.private} onCheckedChange={(v) => void change(() => invoke('person_update', { id: pid, patch: { private: v } }))} />
            {pe.privateToggle}
          </label>
          <NameList
            items={p.aliases}
            empty={pe.noAliases}
            field={pe.aliasField}
            addLabel={pe.addAlias}
            removeLabel={pe.removeAlias}
            onAdd={(v) => aliases({ add: [v] })}
            onRemove={(v) => aliases({ remove: [v] })}
          />
          <NameList
            items={d.emails}
            empty={pe.noEmails}
            field={pe.emailField}
            addLabel={pe.addEmail}
            removeLabel={pe.removeEmail}
            inputMode="email"
            onAdd={(v) => aliases({ add_emails: [v] })}
            onRemove={(v) => aliases({ remove_emails: [v] })}
          />
          {d.merged.length > 0 && (
            <>
              <h3 className="t-section mt-4">{pe.mergedList}</h3>
              <ul className="list" aria-label={pe.mergedList}>
                {d.merged.map((m) => (
                  <li key={m.id} className="lh-row" data-testid="merged-entity">
                    <span className="flex-1">
                      {m.name}
                      {m.aliases.length > 0 && <span className="text-small text-fg-2"> · {m.aliases.join(', ')}</span>}
                    </span>
                    <Button
                      size="sm"
                      aria-label={pe.splitLabel(m.name)}
                      onClick={() =>
                        void act(() => invoke('person_split', { id: m.id }), pe.splitDone(m.name)).catch(() => {})
                      }
                    >
                      {pe.split}
                    </Button>
                  </li>
                ))}
              </ul>
            </>
          )}
          <Button size="sm" onClick={() => setEditing(false)}>
            {pe.editDone}
          </Button>
        </Section>
        )}

        <Section
          first={!editing && !prep && !recording}
          title={pe.factsTitle}
          aside={
            <Button variant="link" size="sm" className="h-auto" aria-expanded={noting} onClick={() => setNoting((n) => !n)}>
              {pe.addFact}
            </Button>
          }
        >
          {!d.facts.length && <p className="m-0 text-small text-fg-2">{pe.noFacts}</p>}
          {d.facts.length > 0 && (
            <ul className="m-0 flex list-none flex-col gap-1 p-0" aria-label={pe.factsTitle}>
              {d.facts.map((f) => (
                <li key={f.id} data-testid="person-fact" className="flex flex-wrap items-baseline gap-2">
                  <span className="flex-1">{f.text}</span>
                  {f.private && <Icon name="lock" size={12} className="text-fg-2" role="img" aria-hidden={false} aria-label={pe.private} />}
                  <span className="text-small text-fg-2">
                    {f.source.type === 'thread' ? (
                      <a className="link-btn" href={href({ page: 'chat', threadId: f.source.thread_id, seq: f.source.seq })}>
                        {factSourceText(f.source)}
                      </a>
                    ) : (
                      factSourceText(f.source)
                    )}
                    {' · '}
                    <span className="tabular">{dateText(f.valid_from)}</span>
                  </span>
                  {editing ? (
                    <Button
                      variant="ghost"
                      size="sm"
                      aria-label={pe.duplicateLabel(f.text)}
                      onClick={() => void act(() => invoke('memory_forget', { id: f.id }), pe.duplicateDone)}
                    >
                      {pe.duplicate}
                    </Button>
                  ) : (
                    <Button variant="ghost" size="sm" onClick={() => navigate({ page: 'memory', factId: f.id })}>
                      {t.memoryEdit}
                    </Button>
                  )}
                </li>
              ))}
            </ul>
          )}
          {noting && (
            <NoteForm
              onAdd={async (text) => {
                await act(() => invoke('person_note', { id: pid, note: { text } }), pe.noteAdded)
                setNoting(false)
              }}
            />
          )}
        </Section>

        <Section title={pe.interactions}>
          {!d.interactions.length && <p className="m-0 text-small text-fg-2">{pe.noInteractions}</p>}
          {d.interactions.length > 0 && (
            <ol className="m-0 flex list-none flex-col gap-2 p-0" aria-label={pe.interactions}>
              {d.interactions.map((x) => (
                <li key={x.id} data-testid="interaction" className="lh-card flex items-start gap-3 px-4 py-2">
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2 text-small">
                      <Badge variant="info">{pe.interactionKind[x.kind] ?? x.kind}</Badge>
                      <span className="tabular">{dateText(x.date)}</span>
                      <span className="text-fg-2">
                        ·{' '}
                        {x.source.type === 'chat' ? (
                          <a className="link-btn" href={href({ page: 'chat', threadId: x.source.thread_id, seq: x.source.seq })}>
                            {interactionSourceText(x.source)}
                          </a>
                        ) : (
                          interactionSourceText(x.source)
                        )}
                      </span>
                      {x.people.length > 1 && (
                        <span className="text-fg-2">
                          · {x.people.filter((o) => o.id !== pid).map((o) => o.name).join(', ')}
                        </span>
                      )}
                    </div>
                    {x.note && <p className="m-0 mt-1">{x.note}</p>}
                  </div>
                  {editing && (
                    <Button
                      size="sm"
                      variant="ghost"
                      aria-label={pe.deleteInteraction(dateText(x.date))}
                      onClick={() => void act(() => invoke('interaction_delete', { id: x.id }), pe.deleted).catch(() => {})}
                    >
                      {pe.delete}
                    </Button>
                  )}
                </li>
              ))}
            </ol>
          )}
        </Section>

        {d.waiting.length > 0 && (
          <Section title={pe.waitingTitle}>
            <ul className="list" aria-label={pe.waitingTitle}>
              {d.waiting.map((w) => (
                <li key={w.id} className="lh-row" data-testid="person-waiting">
                  <span className="flex-1">{w.title}</span>
                  {w.due && <span className="chip date">{w.due.display ?? w.due.text}</span>}
                </li>
              ))}
            </ul>
          </Section>
        )}

        <Section title={pe.upcoming}>
          {!d.upcoming.length && <p className="m-0 text-small text-fg-2">{pe.noUpcoming}</p>}
          {p.kind === 'person' && (
            <p className="m-0 mb-2 text-small text-fg-2" data-testid="meeting-match-hint">
              {d.emails.length ? pe.matchByEmail(d.emails, [p.name, ...p.aliases]) : pe.matchNoEmail([p.name, ...p.aliases])}
            </p>
          )}
          {d.upcoming.length > 0 && (
            <ul className="list" aria-label={pe.upcoming}>
              {d.upcoming.map((e) => (
                <li key={`${e.calendar_id}/${e.instance}`} className="lh-row" data-testid="person-meeting">
                  <span className="chip date">{meetingText(e.start)}</span>
                  <span className="flex-1">{e.title}</span>
                </li>
              ))}
            </ul>
          )}
        </Section>
      </div>
      <Dialog open={removing} onOpenChange={setRemoving}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{pe.removeTitle(p.name)}</DialogTitle>
            <DialogDescription>{pe.removeText}</DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="ghost" onClick={() => setRemoving(false)}>
              {pe.removeCancel}
            </Button>
            <Button variant="danger" onClick={() => void remove()}>
              {pe.remove}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <MergeDialog
        open={merging}
        onOpenChange={setMerging}
        d={d}
        onPick={(from, name) => {
          setMerging(false)
          setEditing(true)
          void change(() => invoke('person_merge', { id: pid, from }), pe.merged(name))
        }}
      />
    </div>
  )
}

/** Names or emails: each removable, one added at a time. */
function NameList({
  items,
  empty,
  field,
  addLabel,
  removeLabel,
  inputMode,
  onAdd,
  onRemove,
}: {
  items: string[]
  empty: string
  field: string
  addLabel: string
  removeLabel: (v: string) => string
  inputMode?: 'email'
  onAdd: (v: string) => Promise<void>
  onRemove: (v: string) => Promise<void>
}) {
  const [v, setV] = useState('')
  const id = useId()
  const submit = async (e: FormEvent) => {
    e.preventDefault()
    if (!v.trim()) return
    await onAdd(v.trim())
    setV('')
  }
  return (
    <div className="mb-3">
      {items.length ? (
        <ul className="m-0 flex list-none flex-wrap gap-1 p-0" aria-label={field}>
          {items.map((a) => (
            <li key={a} className="chip ctx gap-1" data-testid="name-chip">
              {a}
              <button type="button" className="inline-grid size-4 place-items-center rounded-xs text-fg-2 hover:text-fg" aria-label={removeLabel(a)} onClick={() => void onRemove(a)}>
                <Icon name="close" size={10} />
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <p className="m-0 text-small text-fg-2">{empty}</p>
      )}
      <form className="mt-2 flex flex-wrap items-center gap-2" onSubmit={submit}>
        <label htmlFor={id} className="sr-only">
          {field}
        </label>
        <Input id={id} inputMode={inputMode} className="max-w-64" placeholder={field} value={v} onChange={(e) => setV(e.target.value)} />
        <Button type="submit" size="sm" disabled={!v.trim()}>
          {addLabel}
        </Button>
      </form>
    </div>
  )
}

/** «Добавить заметку»: a private fact about the person. */
function NoteForm({ onAdd }: { onAdd: (text: string) => Promise<void> }) {
  const [text, setText] = useState('')
  const id = useId()
  const submit = async (e: FormEvent) => {
    e.preventDefault()
    if (!text.trim()) return
    try {
      await onAdd(text.trim())
      setText('')
    } catch {
      // shown by the page
    }
  }
  return (
    <form className="mt-3 flex flex-wrap items-end gap-2" onSubmit={submit}>
      <label htmlFor={id} className="sr-only">
        {pe.noteField}
      </label>
      <Input id={id} className="min-w-64 flex-1" placeholder={pe.notePlaceholder} value={text} onChange={(e) => setText(e.target.value)} />
      <Button type="submit" disabled={!text.trim()}>
        {pe.addNote}
      </Button>
    </form>
  )
}

/** «Записать встречу или разговор»: kind, a date or a phrase («вчера»), a note. */
function InteractionForm({ onAdd }: { onAdd: (r: { kind: string; date?: string; when?: string; note?: string }) => Promise<void> }) {
  const [kind, setKind] = useState('conversation')
  const [when, setWhen] = useState('')
  const [note, setNote] = useState('')
  const base = useId()
  const submit = async (e: FormEvent) => {
    e.preventDefault()
    try {
      await onAdd({ kind, ...whenFields(when), ...(note.trim() ? { note: note.trim() } : {}) })
      setWhen('')
      setNote('')
    } catch {
      // shown by the page
    }
  }
  return (
    <form className="lh-card mt-3 flex flex-col gap-2 px-4 py-3" onSubmit={submit} aria-label={pe.addInteraction}>
      <div className="flex flex-wrap items-end gap-3">
        <div className="flex flex-col gap-1">
          <label htmlFor={`${base}-kind`} className="text-small text-fg-2">
            {pe.kindOf}
          </label>
          <NativeSelect id={`${base}-kind`} value={kind} onChange={(e) => setKind(e.target.value)}>
            {INTERACTION_KINDS.map((k) => (
              <option key={k} value={k}>
                {pe.interactionKind[k]}
              </option>
            ))}
          </NativeSelect>
        </div>
        <div className="flex flex-col gap-1">
          <label htmlFor={`${base}-when`} className="text-small text-fg-2">
            {pe.whenField}
          </label>
          <Input id={`${base}-when`} className="w-48" placeholder={pe.whenHint} value={when} onChange={(e) => setWhen(e.target.value)} />
        </div>
      </div>
      <div className="flex flex-col gap-1">
        <label htmlFor={`${base}-note`} className="text-small text-fg-2">
          {pe.note}
        </label>
        <Textarea id={`${base}-note`} value={note} onChange={(e) => setNote(e.target.value)} />
      </div>
      <div>
        <Button type="submit" variant="primary">
          {pe.addInteraction}
        </Button>
      </div>
    </form>
  )
}

/** «Объединить с…»: pick the entity that is the same person. */
function MergeDialog({
  open,
  onOpenChange,
  d,
  onPick,
}: {
  open: boolean
  onOpenChange: (o: boolean) => void
  d: PersonDetail
  onPick: (id: string, name: string) => void
}) {
  const [q, setQ] = useState('')
  const { data, error } = useLoad(() => (open ? invoke('people_list', { kind: 'all', q: q.trim() || undefined }) : Promise.resolve(null)), `${open}\n${q}`)
  const id = useId()
  const others = (data?.people ?? []).filter((x) => x.id !== d.person.id && !d.merged.some((m) => m.id === x.id))
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{pe.mergeTitle(d.person.name)}</DialogTitle>
          <DialogDescription>{pe.mergeLead}</DialogDescription>
        </DialogHeader>
        <label htmlFor={id} className="sr-only">
          {pe.mergeSearch}
        </label>
        <Input id={id} type="search" placeholder={pe.mergeSearch} value={q} onChange={(e) => setQ(e.target.value)} className="my-3" />
        {error && <ErrorLine text={error} />}
        {data && !others.length && <p className="m-0 text-small text-fg-2">{pe.nothingFound}</p>}
        <ul className="list max-h-72 overflow-auto" aria-label={pe.mergeSearch}>
          {others.map((x) => (
            <li key={x.id}>
              <button type="button" className="lh-row w-full text-left" aria-label={pe.mergeInto(x.name)} onClick={() => onPick(x.id, x.name)}>
                <span className="flex-1">{x.name}</span>
                {x.aliases.length > 0 && <span className="truncate text-small text-fg-2">{x.aliases.join(', ')}</span>}
              </button>
            </li>
          ))}
        </ul>
      </DialogContent>
    </Dialog>
  )
}
