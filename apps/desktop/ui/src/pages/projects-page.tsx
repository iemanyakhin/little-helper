import { useEffect, useState, type FormEvent } from 'react'
import { navigate } from '@/app/route'
import { Icon } from '@/components/lh/icons'
import { Empty, ErrorLine, Page, useLoad } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { invoke } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { cn } from '@/lib/utils'
import { dayOf, pj, type AdoptPlan, type NewWorkspace, type TemplateInfo, type TemplateList, type Workspace } from '@/lib/workspaces'

/** One project card: name, template, path, status, last opened. */
function ProjectCard({ w }: { w: Workspace }) {
  const status = pj.status(w.status)
  return (
    <button
      type="button"
      className="lh-card goal-card click text-left"
      data-testid="project-card"
      onClick={() => navigate({ page: 'project', workspaceId: w.id })}
    >
      <div className="between">
        <h3 className="min-w-0 truncate">{w.name}</h3>
        {status && <Badge variant={status[1]}>{status[0]}</Badge>}
      </div>
      <span className="truncate text-small text-fg-2" title={w.path}>
        <Icon name="folder" size={12} className="mr-1 inline align-[-1px]" aria-hidden />
        {w.path}
      </span>
      <div className="between text-small text-fg-2">
        <span>
          {pj.template}: {w.template ?? pj.noTemplate}
        </span>
        <span className="tabular">{w.last_opened_at ? pj.lastOpened(dayOf(w.last_opened_at)) : pj.never}</span>
      </div>
    </button>
  )
}

/**
 * Projects (spec: desktop-projects): cards of the registered workspace projects, «Новый
 * проект» and «Добавить папку»; the empty state explains what a project is.
 */
export function ProjectsPage() {
  const { data, error } = useLoad(() => invoke('workspaces_list'))
  const [creating, setCreating] = useState(false)
  const [adopting, setAdopting] = useState(false)
  const list = data ?? []
  return (
    <Page
      title={pj.title}
      wide
      lead={data ? pj.lead(list.length) : undefined}
      actions={
        <>
          <Button onClick={() => setAdopting(true)}>{pj.addFolder}</Button>
          <Button variant="primary" onClick={() => setCreating(true)}>
            {pj.newProject}
          </Button>
        </>
      }
    >
      {error && <ErrorLine text={error} />}
      {data && !list.length && <Empty>{pj.empty}</Empty>}
      {list.length > 0 && (
        <div className="grid2" role="list" aria-label={pj.title}>
          {list.map((w) => (
            <div role="listitem" key={w.id}>
              <ProjectCard w={w} />
            </div>
          ))}
        </div>
      )}
      <NewProjectDialog open={creating} onOpenChange={setCreating} />
      <AddFolderDialog open={adopting} onOpenChange={setAdopting} />
    </Page>
  )
}

/** The folder a project gets: `<location>/<name>` with `/` and `:` replaced, as the daemon does. */
const folderOf = (location: string, name: string) =>
  `${location.replace(/\/+$/, '')}/${name.trim().replace(/[/:]/g, '-')}`

export function NewProjectDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-xl">{open && <NewProject close={() => onOpenChange(false)} />}</DialogContent>
    </Dialog>
  )
}

function NewProject({ close }: { close: () => void }) {
  const [list, setList] = useState<TemplateList | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [picked, setPicked] = useState<string>('')
  const [name, setName] = useState('')
  const [location, setLocation] = useState('')
  const [edited, setEdited] = useState(false)
  const [vars, setVars] = useState<Record<string, string>>({})
  const [runAfter, setRunAfter] = useState(false)
  const [busy, setBusy] = useState(false)

  const suggested = (tpl: TemplateInfo | undefined, l: TemplateList) => tpl?.suggested_location ?? l.projects_root

  const choose = (tpl: TemplateInfo, l: TemplateList, keepLocation = false) => {
    setPicked(tpl.name)
    setVars(Object.fromEntries(tpl.variables.map((v) => [v.name, v.default ?? ''])))
    setRunAfter(false)
    if (!keepLocation) setLocation(suggested(tpl, l))
  }

  useEffect(() => {
    let live = true
    invoke('templates_list').then(
      (l) => {
        if (!live) return
        setList(l)
        const first = l.templates.find((x) => x.name === 'general') ?? l.templates[0]
        if (first) choose(first, l)
        else setLocation(l.projects_root)
      },
      (e) => live && setError(commandError(e)),
    )
    return () => {
      live = false
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const tpl = list?.templates.find((x) => x.name === picked)

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    if (!name.trim()) return
    const request: NewWorkspace = { name: name.trim() }
    if (tpl) request.template = tpl.name
    if (location.trim()) request.location = location.trim()
    const variables = Object.fromEntries(Object.entries(vars).filter(([, v]) => v.trim()))
    if (Object.keys(variables).length) request.variables = variables
    if (runAfter && tpl?.post_create.length) request.approve_post_create = true
    setBusy(true)
    setError(null)
    try {
      const created = await invoke('workspace_create', { request })
      close()
      navigate({ page: 'project', workspaceId: created.workspace.id })
    } catch (x) {
      setError(commandError(x))
    } finally {
      setBusy(false)
    }
  }

  return (
    <form onSubmit={submit} className="contents" aria-label={pj.newTitle}>
      <DialogHeader>
        <DialogTitle>{pj.newTitle}</DialogTitle>
        <DialogDescription>{pj.newLead}</DialogDescription>
      </DialogHeader>
      <div className="stack max-h-[60vh] overflow-auto">
        {list && (
          <fieldset className="m-0 border-0 p-0">
            <legend className="mb-1.5 text-small text-fg-2">{pj.templates}</legend>
            <div className="grid gap-2 sm:grid-cols-2">
              {list.templates.map((x) => (
                <label
                  key={x.name}
                  className={cn(
                    'lh-card flex cursor-default flex-col gap-1 p-3',
                    picked === x.name && 'border-accent-subtle-border bg-accent-subtle',
                  )}
                  data-testid="template-card"
                >
                  <span className="flex items-center gap-2">
                    <input
                      type="radio"
                      name="template"
                      value={x.name}
                      checked={picked === x.name}
                      onChange={() => choose(x, list, edited)}
                    />
                    <b className="font-medium">{x.name}</b>
                    {x.source !== 'builtin' && <Badge variant="outline">{pj.source(x.source)}</Badge>}
                  </span>
                  <span className="text-small text-fg-2">{x.description}</span>
                </label>
              ))}
            </div>
          </fieldset>
        )}
        <label className="block">
          <span className="text-small text-fg-2">{pj.name}</span>
          <Input value={name} onChange={(e) => setName(e.target.value)} placeholder={pj.namePh} required />
        </label>
        <label className="block">
          <span className="text-small text-fg-2">{pj.location}</span>
          <Input
            value={location}
            onChange={(e) => {
              setLocation(e.target.value)
              setEdited(true)
            }}
          />
          {name.trim() && location.trim() && (
            <span className="mt-1 block text-small text-fg-2">{pj.locationHint(folderOf(location.trim(), name))}</span>
          )}
        </label>
        {tpl && tpl.variables.length > 0 && (
          <fieldset className="m-0 flex flex-col gap-2 border-0 p-0 pt-2">
            <legend className="mb-1.5 text-small text-fg-2">{pj.variables}</legend>
            {tpl.variables.map((v) => (
              <label key={v.name} className="block">
                <span className="text-small">{v.prompt ?? v.name}</span>
                <Input
                  value={vars[v.name] ?? ''}
                  placeholder={v.default}
                  onChange={(e) => setVars((o) => ({ ...o, [v.name]: e.target.value }))}
                />
              </label>
            ))}
          </fieldset>
        )}
        {tpl && tpl.post_create.length > 0 && (
          <section aria-label={pj.commands} className="stack">
            <span className="text-small text-fg-2">{pj.commands}</span>
            <ul className="m-0 list-none p-0">
              {tpl.post_create.map((c) => (
                <li key={c}>
                  <code className="text-small">{c}</code>
                </li>
              ))}
            </ul>
            <label className="flex items-center gap-2">
              <input type="checkbox" className="lh-check" checked={runAfter} onChange={(e) => setRunAfter(e.target.checked)} />
              <span>{pj.runAfter}</span>
            </label>
            {!runAfter && <span className="text-small text-fg-2">{pj.runAfterHint}</span>}
          </section>
        )}
        {error && <ErrorLine text={error} />}
      </div>
      <DialogFooter>
        <Button variant="ghost" onClick={close}>
          {pj.cancel}
        </Button>
        <Button type="submit" variant="primary" disabled={busy || !name.trim() || !list}>
          {busy ? pj.creating : pj.create}
        </Button>
      </DialogFooter>
    </form>
  )
}

export function AddFolderDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">{open && <AddFolder close={() => onOpenChange(false)} />}</DialogContent>
    </Dialog>
  )
}

/** «Добавить папку»: the plan first (nothing written), then «Добавить» confirms. */
function AddFolder({ close }: { close: () => void }) {
  const [path, setPath] = useState('')
  const [plan, setPlan] = useState<AdoptPlan | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const showPlan = async (e: FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setError(null)
    try {
      setPlan(await invoke('workspace_adopt', { request: { path: path.trim() } }))
    } catch (x) {
      setError(commandError(x))
    } finally {
      setBusy(false)
    }
  }
  const confirm = async () => {
    if (!plan) return
    setBusy(true)
    setError(null)
    try {
      const done = await invoke('workspace_adopt', { request: { path: plan.path, confirm: true } })
      close()
      if (done.workspace) navigate({ page: 'project', workspaceId: done.workspace.id })
    } catch (x) {
      setError(commandError(x))
    } finally {
      setBusy(false)
    }
  }

  return (
    <form onSubmit={showPlan} className="contents" aria-label={pj.adoptTitle}>
      <DialogHeader>
        <DialogTitle>{pj.adoptTitle}</DialogTitle>
        <DialogDescription>{pj.adoptLead}</DialogDescription>
      </DialogHeader>
      <label className="block">
        <span className="text-small text-fg-2">{pj.adoptPath}</span>
        <Input
          value={path}
          onChange={(e) => {
            setPath(e.target.value)
            setPlan(null)
          }}
          placeholder={pj.adoptPathPh}
          required
        />
      </label>
      {plan && (
        <section aria-label={pj.planWrites} className="stack" data-testid="adopt-plan">
          <p className="m-0">
            <b className="font-medium">{plan.name}</b> <span className="text-small text-fg-2">{plan.path}</span>
          </p>
          {plan.existing && <p className="m-0 text-small">{pj.planExisting}</p>}
          <p className="m-0 text-small text-fg-2">{pj.planGit(plan.git_repo)}</p>
          {plan.writes.length ? (
            <div>
              <span className="text-small text-fg-2">{pj.planWrites}</span>
              <ul className="m-0 list-none p-0">
                {plan.writes.map((f) => (
                  <li key={f}>
                    <code className="text-small">{f}</code>
                  </li>
                ))}
              </ul>
            </div>
          ) : (
            <p className="m-0 text-small text-fg-2">{pj.planNothing}</p>
          )}
          <p className="m-0 text-small">{pj.planFacts(plan.facts_to_import)}</p>
          <p className="callout m-0 text-small">{pj.planUntouched}</p>
        </section>
      )}
      {error && <ErrorLine text={error} />}
      <DialogFooter>
        <Button variant="ghost" onClick={close}>
          {pj.cancel}
        </Button>
        {plan ? (
          <Button variant="primary" onClick={() => void confirm()} disabled={busy}>
            {pj.adopt}
          </Button>
        ) : (
          <Button type="submit" variant="primary" disabled={busy || !path.trim()}>
            {pj.showPlan}
          </Button>
        )}
      </DialogFooter>
    </form>
  )
}
