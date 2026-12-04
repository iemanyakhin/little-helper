import { ChevronLeft } from 'lucide-react'
import { useState, type FormEvent } from 'react'
import { navigate } from '@/app/route'
import { ErrorLine, Section, useLoad } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Kbd } from '@/components/ui/kbd'
import { Switch } from '@/components/ui/switch'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { ch } from '@/lib/chat/threads'
import { ProjectThreads } from './project-threads'
import { PlanPanel } from '@/components/lh/gantt'
import { pl } from '@/lib/plan'
import { NativeSelect } from '@/components/ui/native-select'
import { toast } from '@/components/ui/toast'
import { invoke, type Project } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { dayOf, pj, type OpenTarget, type WorkspaceDetail } from '@/lib/workspaces'

const OPENERS: [OpenTarget, string][] = [
  ['finder', pj.openFinder],
  ['terminal', pj.openTerminal],
  ['vscode', pj.openVsCode],
]

/**
 * A project page (spec: desktop-projects): overview (path, template, git), open in Finder /
 * Terminal / VS Code (the app takes the path from the daemon), pending post-create commands,
 * linked outcomes with their open actions, goals, threads and the project's memory facts.
 */
export function ProjectPage({ id }: { id: string }) {
  const { data: d, setData, error } = useLoad(() => invoke('workspace_get', { id }), id)
  const [actionError, setActionError] = useState<string | null>(null)
  const [renaming, setRenaming] = useState(false)
  const [removing, setRemoving] = useState(false)
  const [busy, setBusy] = useState(false)
  const [forgetMemory, setForgetMemory] = useState(false)
  const [tab, setTab] = useState('chats')

  const refresh = async () => setData(await invoke('workspace_get', { id }))
  const act = async (f: () => Promise<unknown>) => {
    setBusy(true)
    setActionError(null)
    try {
      await f()
    } catch (x) {
      setActionError(commandError(x))
    } finally {
      setBusy(false)
    }
  }

  const back = (
    <Button variant="ghost" size="sm" className="-ml-2" onClick={() => navigate({ page: 'projects' })}>
      <ChevronLeft aria-hidden className="size-3.5" strokeWidth={1.5} />
      {pj.back}
    </Button>
  )
  if (!d)
    return (
      <div className="screen center">
        {back}
        {error ? <ErrorLine text={error} /> : <p className="text-fg-2">…</p>}
      </div>
    )
  const w = d.workspace
  const status = pj.status(w.status)
  const [gitLabel, gitVariant] = pj.gitBadge(d.git)

  return (
    <div className="screen center">
      {back}
      <div className="screen-head mt-3">
        <div className="min-w-0">
          {renaming ? (
            <RenameForm
              name={w.name}
              onCancel={() => setRenaming(false)}
              onSave={(name) =>
                act(async () => {
                  await invoke('workspace_rename', { id: w.id, name })
                  setRenaming(false)
                  await refresh()
                })
              }
            />
          ) : (
            <h1 className="t-title">{w.name}</h1>
          )}
          <div className="mt-2 flex flex-wrap items-center gap-2">
            {status && <Badge variant={status[1]}>{status[0]}</Badge>}
            <Badge variant={gitVariant}>{gitLabel}</Badge>
            <span className="text-small text-fg-2">
              {pj.template}: {w.template ?? pj.noTemplate}
            </span>
          </div>
        </div>
        {!renaming && (
          <div className="btn-row">
            <Button variant="primary" size="sm" onClick={() => navigate({ page: 'chat', newIn: w.id })}>
              {ch.newChat}
              <Kbd aria-hidden className="border-on-accent/40 bg-transparent text-on-accent">
                ⌘N
              </Kbd>
            </Button>
            <Button variant="ghost" size="sm" onClick={() => setRenaming(true)}>
              {pj.rename}
            </Button>
            <Button variant="ghost" size="sm" onClick={() => setRemoving(true)}>
              {pj.remove}
            </Button>
          </div>
        )}
      </div>

      <div className="btn-row mt-3" role="group" aria-label={pj.path}>
        {OPENERS.map(([target, label]) => (
          <Button
            key={target}
            disabled={w.status === 'missing'}
            onClick={() => void act(() => invoke('workspace_open', { id: w.id, target }))}
          >
            {label}
          </Button>
        ))}
      </div>
      {actionError && <ErrorLine text={actionError} />}

      {d.post_create.length > 0 && (
        <Section title={pj.postCreate} lead={pj.postCreateLead}>
          <ul className="m-0 mb-2 list-none p-0">
            {d.post_create.map((c) => (
              <li key={c}>
                <code className="text-small">{c}</code>
              </li>
            ))}
          </ul>
          <div className="btn-row">
            <Button
              variant="primary"
              disabled={busy}
              onClick={() =>
                void act(async () => {
                  const r = await invoke('workspace_post_create', { id: w.id, approve: true })
                  toast({
                    title: pj.ran(r.ran.filter((x) => x.ok).length, r.ran.length),
                    variant: r.ran.every((x) => x.ok) ? 'success' : undefined,
                  })
                  await refresh()
                })
              }
            >
              {pj.run}
            </Button>
            <Button
              variant="ghost"
              disabled={busy}
              onClick={() =>
                void act(async () => {
                  await invoke('workspace_post_create', { id: w.id, approve: false })
                  await refresh()
                })
              }
            >
              {pj.cancelCommands}
            </Button>
          </div>
        </Section>
      )}

      <Tabs value={tab} onValueChange={setTab} className="mt-5">
        <TabsList>
          <TabsTrigger value="chats">{ch.tabChats}</TabsTrigger>
          <TabsTrigger value="plan">{pl.tab}</TabsTrigger>
          <TabsTrigger value="about">{ch.tabAbout}</TabsTrigger>
        </TabsList>
        <TabsContent value="plan">{tab === 'plan' && <PlanPanel scope="workspace" id={w.id} />}</TabsContent>
        <TabsContent value="chats">
          <ProjectThreads workspaceId={w.id} name={w.name} />
        </TabsContent>
        <TabsContent value="about">
          <Overview d={d} />

          <Outcomes d={d} act={act} refresh={refresh} />

          <Section title={pj.goals}>
            {d.goals.length ? (
              <ul className="list">
                {d.goals.map((g) => (
                  <li key={g.id} className="lh-row">
                    <button type="button" className="link-btn title text-left" onClick={() => navigate({ page: 'goal', goalId: g.id })}>
                      {g.title}
                    </button>
                  </li>
                ))}
              </ul>
            ) : (
              <p className="m-0 text-small text-fg-2">{pj.noGoals}</p>
            )}
          </Section>

          <Section title={pj.facts}>
            {d.facts.length ? (
              <ul className="list">
                {d.facts.map((f) => (
                  <li key={f.id} className="lh-row">
                    <span className="title">{f.text}</span>
                    {f.private && (
                      <span className="meta">
                        <Badge variant="outline">{pj.privateFact}</Badge>
                      </span>
                    )}
                  </li>
                ))}
              </ul>
            ) : (
              <p className="m-0 text-small text-fg-2">{pj.noFacts}</p>
            )}
          </Section>
        </TabsContent>
      </Tabs>

      <Dialog open={removing} onOpenChange={setRemoving}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{pj.removeTitle(w.name)}</DialogTitle>
            <DialogDescription>{pj.removeText}</DialogDescription>
          </DialogHeader>
          {d.facts.length > 0 && (
            <div className="my-3 flex items-start gap-3">
              <Switch id="forget-memory" checked={forgetMemory} onCheckedChange={setForgetMemory} aria-describedby="forget-memory-hint" />
              <div>
                <label htmlFor="forget-memory" className="text-body">
                  {pj.forgetMemory(d.facts.length)}
                </label>
                <p id="forget-memory-hint" className="m-0 text-small text-fg-2">
                  {pj.forgetMemoryHint}
                </p>
              </div>
            </div>
          )}
          <DialogFooter>
            <Button variant="ghost" onClick={() => setRemoving(false)}>
              {pj.cancel}
            </Button>
            <Button
              variant="danger"
              disabled={busy}
              onClick={() =>
                void act(async () => {
                  const forget = forgetMemory && d.facts.length > 0
                  const r = await invoke('workspace_remove', { id: w.id, forgetMemory: forget })
                  setRemoving(false)
                  toast({ title: pj.removed(w.name), description: forget ? pj.memoryErased(r.forgotten_facts) : undefined })
                  navigate({ page: 'projects' })
                })
              }
            >
              {pj.remove}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  )
}

function Overview({ d }: { d: WorkspaceDetail }) {
  const w = d.workspace
  const g = d.git
  return (
    <Section title={pj.overview}>
      <dl className="kv">
        <dt>{pj.path}</dt>
        <dd className="break-all">
          <code className="text-small">{w.path}</code>
        </dd>
        <dt>{pj.template}</dt>
        <dd>{w.template ?? pj.noTemplate}</dd>
        <dt>{pj.git}</dt>
        <dd>
          {g.repo ? (
            <>
              {g.branch && (
                <>
                  {pj.branch} <code className="text-small">{g.branch}</code> ·{' '}
                </>
              )}
              {g.clean ? pj.clean : `${pj.dirty} (${pj.changed(g.changed)})`}
            </>
          ) : (
            pj.noRepo
          )}
        </dd>
        {g.repo && (
          <>
            <dt>{pj.remote}</dt>
            <dd className="break-all">{g.remote ?? pj.noRemote}</dd>
          </>
        )}
        {g.last_commit && (
          <>
            <dt>{pj.lastCommit}</dt>
            <dd>{g.last_commit}</dd>
          </>
        )}
        <dt>{pj.opened}</dt>
        <dd className="tabular">{w.last_opened_at ? dayOf(w.last_opened_at) : pj.never}</dd>
        {d.policy.privacy === 'local-only' && (
          <>
            <dt>{pj.privacy}</dt>
            <dd>{pj.localOnly}</dd>
          </>
        )}
      </dl>
    </Section>
  )
}

function Outcomes({
  d,
  act,
  refresh,
}: {
  d: WorkspaceDetail
  act: (f: () => Promise<unknown>) => Promise<void>
  refresh: () => Promise<void>
}) {
  const w = d.workspace
  const [all, setAll] = useState<Project[] | null>(null)
  const [pick, setPick] = useState('')
  const linked = new Set(d.outcomes.map((o) => o.project.id))
  const free = (all ?? []).filter((p) => !linked.has(p.id))
  const loadAll = () =>
    invoke('projects_list').then(
      (p) => setAll(p),
      () => setAll([]),
    )
  const link = (e: FormEvent) => {
    e.preventDefault()
    if (!pick) return
    void act(async () => {
      await invoke('workspace_link_outcome', { id: w.id, projectId: pick })
      setPick('')
      setAll(null)
      await refresh()
    })
  }
  return (
    <Section title={pj.outcomes}>
      {d.outcomes.length ? (
        <div className="stack">
          {d.outcomes.map((o) => (
            <div key={o.project.id} className="lh-card stack p-3" data-testid="outcome">
              <div className="between">
                <b className="font-medium">{o.project.outcome}</b>
                <Button
                  variant="ghost"
                  size="sm"
                  aria-label={pj.unlink(o.project.outcome)}
                  onClick={() =>
                    void act(async () => {
                      await invoke('workspace_unlink_outcome', { id: w.id, projectId: o.project.id })
                      await refresh()
                    })
                  }
                >
                  ✕
                </Button>
              </div>
              {o.open_actions.length ? (
                <ul className="list" aria-label={o.project.outcome}>
                  {o.open_actions.map((a) => (
                    <li key={a.id} className="lh-row">
                      <span className="title">{a.title}</span>
                      <span className="meta">
                        {a.contexts.map((c) => (
                          <span key={c} className="chip ctx">
                            {c}
                          </span>
                        ))}
                      </span>
                    </li>
                  ))}
                </ul>
              ) : (
                <span className="text-small text-fg-2">{pj.noActions}</span>
              )}
            </div>
          ))}
        </div>
      ) : (
        <p className="m-0 text-small text-fg-2">{pj.noOutcomes}</p>
      )}
      {all === null ? (
        <Button variant="link" className="mt-2" onClick={() => void loadAll()}>
          {pj.linkOutcome}
        </Button>
      ) : (
        free.length > 0 && (
          <form className="btn-row mt-2" onSubmit={link}>
            <NativeSelect aria-label={pj.linkOutcome} value={pick} onChange={(e) => setPick(e.target.value)}>
              <option value="">—</option>
              {free.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.outcome}
                </option>
              ))}
            </NativeSelect>
            <Button type="submit" disabled={!pick}>
              {pj.link}
            </Button>
          </form>
        )
      )}
    </Section>
  )
}

function RenameForm({ name, onSave, onCancel }: { name: string; onSave: (n: string) => void; onCancel: () => void }) {
  const [value, setValue] = useState(name)
  return (
    <form
      className="btn-row"
      onSubmit={(e) => {
        e.preventDefault()
        if (value.trim()) onSave(value.trim())
      }}
    >
      <Input aria-label={pj.renameLabel} value={value} onChange={(e) => setValue(e.target.value)} autoFocus />
      <Button type="submit" variant="primary" disabled={!value.trim()}>
        {pj.save}
      </Button>
      <Button variant="ghost" onClick={onCancel}>
        {pj.cancel}
      </Button>
    </form>
  )
}
