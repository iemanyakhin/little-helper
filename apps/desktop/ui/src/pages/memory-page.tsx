import { MoreHorizontal, Pin } from 'lucide-react'
import { useCallback, useEffect, useState, type ReactNode } from 'react'
import { useData } from '@/app/data'
import { Extended } from '@/app/mode'
import { navigate } from '@/app/route'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { toast } from '@/components/ui/toast'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { Textarea } from '@/components/ui/textarea'
import { invoke, type MemoryCandidate, type MemoryFact } from '@/lib/api'
import { useBox } from '@/lib/box'
import { commandError } from '@/lib/chat/format'
import { createMemory, KINDS, kindLabel, mcpClientOf, sourceOf, validity, type MemoryController } from '@/lib/memory'
import { cn } from '@/lib/utils'
import { t } from '@/strings'

/** Underline tabs of the prototype (.tabs) on the Radix tabs. */
const TABS = 'lh-tabs h-auto w-full justify-start gap-4 rounded-none bg-transparent p-0'
const TAB =
  'h-auto rounded-none bg-transparent px-0 py-2 shadow-none data-[state=active]:bg-transparent data-[state=active]:shadow-none'

export type MemoryTab = 'facts' | 'people' | 'proposed'

/**
 * Memory screen (memory-ui "Memory screen", "Review queue in the app"; change memory-ux-p1):
 * tabs «Факты · Люди · Предложено запомнить» (nav-v2), facts with search and kind filter, one
 * button «Исправить» and a «…» menu (pin, private, history, «Больше не учитывать», «Удалить
 * навсегда…»); proposed facts to accept (text editable) or reject. `highlight` comes from
 * «Использованы факты» in the chat. `people` is the people list (its own screen component).
 */
export function MemoryPage({ highlight, tab = 'facts', people }: { highlight: string | null; tab?: MemoryTab; people?: ReactNode }) {
  const { setPending } = useData()
  const [m, box] = useBox(() =>
    createMemory(invoke, { openThread: (threadId, seq) => navigate({ page: 'chat', threadId, seq }) }),
  )
  const [banner, setBanner] = useState<string | null>(null)
  const [loaded, setLoaded] = useState(false)
  const setTab = (v: string) => navigate(v === 'people' ? { page: 'people' } : { page: 'memory', proposed: v === 'proposed' })
  const [editing, setEditing] = useState<string | null>(null)
  const [historyOpen, setHistoryOpen] = useState<ReadonlySet<string>>(new Set())
  const [erasing, setErasing] = useState<MemoryFact | null>(null)

  const act = useCallback(
    async (fn: () => Promise<unknown>) => {
      try {
        setBanner(null)
        await fn()
      } catch (e) {
        setBanner(commandError(e))
      }
      box.changed()
      setPending(box.get().pendingCount())
    },
    [box, setPending],
  )

  useEffect(() => {
    const mem = box.get()
    if (highlight) mem.query = { text: '', kind: '' }
    mem.load().then(
      () => {
        box.changed()
        setPending(mem.pendingCount())
        setLoaded(true)
      },
      (e) => setBanner(commandError(e)),
    )
  }, [highlight, box, setPending])

  useEffect(() => {
    if (loaded && highlight)
      document.querySelector(`[data-fact="${CSS.escape(highlight)}"]`)?.scrollIntoView({ block: 'center' })
  }, [loaded, highlight])

  const toggleHistory = (id: string) => {
    if (historyOpen.has(id)) {
      const n = new Set(historyOpen)
      n.delete(id)
      return setHistoryOpen(n)
    }
    setHistoryOpen(new Set(historyOpen).add(id))
    void act(() => m.showHistory(id))
  }

  const facts = m.visible()
  return (
    <div className="screen center">
      <div className="screen-head">
        <div>
          <h1 className="t-title">{t.memoryTitle}</h1>
          <p className="lead">{t.memoryLead}</p>
        </div>
        <Extended>
          {loaded && <span className="text-small text-fg-2 tabular">{t.memoryCount(m.facts.filter((f) => !f.valid_to).length)}</span>}
        </Extended>
      </div>
      {banner && (
        <p role="alert" className="mb-4 rounded-md border border-danger-border bg-danger-bg px-3 py-2 text-danger-fg">
          {banner}
        </p>
      )}
      <Tabs value={tab} onValueChange={setTab}>
        <TabsList className={TABS}>
          <TabsTrigger className={TAB} value="facts">
            {t.memoryFacts}
          </TabsTrigger>
          <TabsTrigger className={TAB} value="people">
            {t.memoryTabPeople}
          </TabsTrigger>
          <TabsTrigger className={TAB} value="proposed">
            {t.memoryProposed} ({m.candidates.length})
          </TabsTrigger>
        </TabsList>
        <TabsContent value="people">{tab === 'people' && people}</TabsContent>
        <TabsContent value="facts">
          <div className="mb-3 flex flex-wrap items-center gap-2">
            <Input
              className="max-w-90"
              type="search"
              aria-label={t.memorySearch}
              placeholder={t.memorySearch}
              value={m.query.text}
              onChange={(e) => {
                box.get().query = { ...box.get().query, text: e.target.value }
                box.changed()
              }}
            />
            <NativeSelect
              className="w-auto"
              aria-label={t.memoryKind}
              value={m.query.kind}
              onChange={(e) => {
                box.get().query = { ...box.get().query, kind: e.target.value }
                box.changed()
              }}
            >
              <option value="">{t.memoryAllKinds}</option>
              {KINDS.map((k) => (
                <option key={k} value={k}>
                  {kindLabel(k)}
                </option>
              ))}
            </NativeSelect>
          </div>
          {loaded && !facts.length && (
            <p className="text-fg-2">{m.facts.length ? t.memoryNoMatch : t.memoryEmpty}</p>
          )}
          <ul className="stack m-0 list-none p-0" aria-label={t.memoryFacts}>
            {facts.map((f) =>
              editing === f.id ? (
                <FactEditor
                  key={f.id}
                  fact={f}
                  onCancel={() => setEditing(null)}
                  onSave={(upd) => {
                    setEditing(null)
                    if (!upd.text && !upd.kind) return
                    void act(async () => {
                      const n = await m.edit(f.id, upd)
                      setHistoryOpen((s) => new Set(s).add(n.id))
                    })
                  }}
                />
              ) : (
                <FactCard
                  key={f.id}
                  fact={f}
                  m={m}
                  highlighted={f.id === highlight}
                  history={historyOpen.has(f.id) ? m.history[f.id] : undefined}
                  historyOpen={historyOpen.has(f.id)}
                  onEdit={() => setEditing(f.id)}
                  onHistory={() => toggleHistory(f.id)}
                  onErase={() => setErasing(f)}
                  act={act}
                />
              ),
            )}
          </ul>
        </TabsContent>
        <TabsContent value="proposed">
          <p className="mt-0 text-fg-2">{t.memoryProposedLead}</p>
          {!m.candidates.length && <p className="text-fg-2">{t.memoryNoProposed}</p>}
          <ul className="stack m-0 list-none p-0" aria-label={t.memoryProposed}>
            {m.candidates.map((c) => (
              <CandidateCard key={c.id} c={c} m={m} act={act} />
            ))}
          </ul>
        </TabsContent>
      </Tabs>
      <Dialog open={!!erasing} onOpenChange={(o) => !o && setErasing(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t.memoryEraseTitle}</DialogTitle>
            <DialogDescription>{t.memoryEraseText}</DialogDescription>
          </DialogHeader>
          <blockquote className="m-0 border-l-2 border-line pl-3">{erasing?.text}</blockquote>
          <DialogFooter>
            <Button variant="ghost" onClick={() => setErasing(null)} autoFocus>
              {t.cancel}
            </Button>
            <Button
              variant="danger"
              onClick={() => {
                const id = erasing!.id
                setErasing(null)
                void act(() => m.erase(id))
              }}
            >
              {t.memoryEraseConfirm}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  )
}

function Source({ item, m }: { item: MemoryFact | MemoryCandidate; m: MemoryController }) {
  const client = mcpClientOf(item)
  if (client)
    return (
      <span>
        {t.memoryFromMcp} {client}
      </span>
    )
  if (!sourceOf(item)) return <span>{t.memoryManual}</span>
  return (
    <Button variant="link" size="sm" className="h-auto" onClick={() => m.openSource(item)}>
      {t.memorySource}
    </Button>
  )
}

function FactCard({
  fact: f,
  m,
  highlighted,
  history,
  historyOpen,
  onEdit,
  onHistory,
  onErase,
  act,
}: {
  fact: MemoryFact
  m: MemoryController
  highlighted: boolean
  history?: MemoryFact[]
  historyOpen: boolean
  onEdit: () => void
  onHistory: () => void
  onErase: () => void
  act: (fn: () => Promise<unknown>) => Promise<void>
}) {
  return (
    <li
      data-fact={f.id}
      data-testid="fact"
      aria-current={highlighted || undefined}
      className={cn('lh-card', highlighted && 'border-attention-border ring-2 ring-attention-border')}
    >
      <div className="flex items-start justify-between gap-3">
        <p className="m-0 text-body-lg">{f.text}</p>
        {f.pinned && (
          <Badge>
            <Pin className="size-3" aria-hidden /> {t.memoryPinned}
          </Badge>
        )}
      </div>
      <div className="mt-1 flex flex-wrap items-center gap-2 text-small text-fg-2">
        <Badge variant="outline">{kindLabel(f.kind)}</Badge>
        {f.private && <Badge variant="info">{t.memoryPrivate}</Badge>}
        <span className="tabular">{validity(f)}</span>
        <Source item={f} m={m} />
      </div>
      <div className="btn-row mt-2">
        <Button size="sm" onClick={onEdit}>
          {t.memoryEdit}
        </Button>
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <Button size="icon" variant="ghost" aria-label={t.memoryMore(f.text)} data-testid="fact-more">
              <MoreHorizontal aria-hidden className="size-4" strokeWidth={1.5} />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent>
            <DropdownMenuItem onSelect={() => void act(() => m.setPinned(f.id, !f.pinned))}>
              {f.pinned ? t.memoryUnpin : t.memoryPin}
            </DropdownMenuItem>
            <DropdownMenuItem onSelect={() => void act(() => m.setPrivate(f.id, !f.private))}>
              {f.private ? t.memoryMakePublic : t.memoryMakePrivate}
            </DropdownMenuItem>
            <DropdownMenuItem onSelect={onHistory}>{historyOpen ? t.memoryHideHistory : t.memoryHistory}</DropdownMenuItem>
            <DropdownMenuItem
              onSelect={() =>
                void act(async () => {
                  await m.forget(f.id)
                  toast({ title: t.memoryForgotten(f.text) })
                })
              }
            >
              {t.memoryForget}
            </DropdownMenuItem>
            <DropdownMenuSeparator />
            <DropdownMenuItem variant="danger" onSelect={onErase}>
              {t.memoryErase}
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
      {history && (
        <ol className="mt-3 mb-0 flex flex-col gap-1 border-l border-line pl-4 text-small" aria-label={t.memoryHistory}>
          {history.map((v) => (
            <li key={v.id} className={cn(v.valid_to && 'text-fg-2')} data-testid="history-item">
              <span className="tabular">{validity(v)}</span>: {v.text}
            </li>
          ))}
        </ol>
      )}
    </li>
  )
}

function FactEditor({
  fact,
  onSave,
  onCancel,
}: {
  fact: MemoryFact
  onSave: (u: { text?: string; kind?: string }) => void
  onCancel: () => void
}) {
  const [text, setText] = useState(fact.text)
  const [kind, setKind] = useState(fact.kind)
  return (
    <li className="lh-card flex flex-col gap-2 border-ring" data-fact={fact.id}>
      <Textarea aria-label={t.memoryText} value={text} onChange={(e) => setText(e.target.value)} rows={2} autoFocus />
      <div className="flex items-center gap-2">
        <NativeSelect aria-label={t.memoryKind} value={kind} onChange={(e) => setKind(e.target.value)}>
          {KINDS.map((k) => (
            <option key={k} value={k}>
              {kindLabel(k)}
            </option>
          ))}
        </NativeSelect>
        <span className="flex-1" />
        <Button variant="ghost" onClick={onCancel}>
          {t.cancel}
        </Button>
        <Button
          variant="primary"
          onClick={() => {
            const upd: { text?: string; kind?: string } = {}
            const v = text.trim()
            if (v && v !== fact.text) upd.text = v
            if (kind !== fact.kind) upd.kind = kind
            onSave(upd)
          }}
        >
          {t.save}
        </Button>
      </div>
    </li>
  )
}

function CandidateCard({
  c,
  m,
  act,
}: {
  c: MemoryCandidate
  m: MemoryController
  act: (fn: () => Promise<unknown>) => Promise<void>
}) {
  const [text, setText] = useState(c.text)
  const [editing, setEditing] = useState(false)
  return (
    <li className="lh-card" data-testid="candidate">
      {editing ? (
        <Textarea aria-label={t.memoryText} value={text} onChange={(e) => setText(e.target.value)} rows={2} autoFocus />
      ) : (
        <p className="m-0 text-body-lg">{text}</p>
      )}
      <div className="mt-1 flex flex-wrap items-center gap-2 text-small text-fg-2">
        <Badge variant="outline">{kindLabel(c.kind)}</Badge>
        {c.private && <Badge variant="info">{t.memoryPrivate}</Badge>}
        <Source item={c} m={m} />
        {c.replaces && (
          <span>
            {t.memoryReplaces}: «{c.replaces_text ?? c.replaces}»
          </span>
        )}
      </div>
      <div className="btn-row mt-2">
        <Button size="sm" variant="primary" onClick={() => void act(() => m.accept(c.id, text))}>
          {t.memoryAccept}
        </Button>
        <Button size="sm" aria-pressed={editing} onClick={() => setEditing((e) => !e)}>
          {t.memoryEdit}
        </Button>
        <Button size="sm" variant="ghost" onClick={() => void act(() => m.reject(c.id))}>
          {t.memoryReject}
        </Button>
      </div>
    </li>
  )
}
