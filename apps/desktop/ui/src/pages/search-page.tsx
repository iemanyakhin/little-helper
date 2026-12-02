import { useEffect, useRef, useState, type FormEvent } from 'react'
import { Extended } from '@/app/mode'
import { navigate } from '@/app/route'
import { Icon } from '@/components/lh/icons'
import { ErrorLine, Page, Section, useLoad } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { invoke } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { KINDS, folderOf, marked, sr, type IndexStatus, type SearchGroup, type SearchResponse } from '@/lib/search'
import type { Workspace } from '@/lib/workspaces'
import '@/styles/search.css'

const KIND_ICON: Record<string, string> = {
  spreadsheet: '▦',
  document: '¶',
  presentation: '▭',
  pdf: 'PDF',
  text: 'T',
}

/** Hits shown per file before «ещё N». */
const SHOWN = 3

function Snippet({ text, ranges }: { text: string; ranges: [number, number][] }) {
  return (
    <span className="search-snippet">
      {marked(text, ranges).map((p, i) => (p.hit ? <mark key={i}>{p.text}</mark> : <span key={i}>{p.text}</span>))}
    </span>
  )
}

function ResultGroup({
  g,
  projects,
  onError,
}: {
  g: SearchGroup
  projects: Map<string, string>
  onError: (e: string) => void
}) {
  const [all, setAll] = useState(false)
  const open = (reveal: boolean) => invoke('search_open', { path: g.path, reveal }).catch((e) => onError(commandError(e)))
  const hits = all ? g.hits : g.hits.slice(0, SHOWN)
  return (
    <article className="lh-card search-group" data-testid="search-group" aria-label={g.name}>
      <div className="between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <span className="search-kind" aria-hidden>
            {KIND_ICON[g.kind] ?? '·'}
          </span>
          <div className="min-w-0">
            <h3 className="m-0 truncate">{g.name}</h3>
            <span className="block truncate text-small text-fg-2" title={g.path}>
              {folderOf(g.path)}
            </span>
          </div>
        </div>
        <div className="btn-row shrink-0">
          {g.projects.map((p) => projects.get(p)).filter(Boolean).map((n) => (
            <Badge key={n} variant="neutral">
              {n}
            </Badge>
          ))}
          <Button size="sm" onClick={() => open(false)} aria-label={sr.openFile(g.name)}>
            {sr.open}
          </Button>
          <Button size="sm" variant="ghost" onClick={() => open(true)} aria-label={sr.revealFile(g.name)}>
            <Icon name="folder" size={14} aria-hidden />
          </Button>
        </div>
      </div>
      <ul className="search-hits">
        {hits.map((h) => (
          <li key={h.locator} data-testid="search-hit">
            <span className="search-locator" title={h.cite}>
              {h.label}
            </span>
            <Snippet text={h.snippet} ranges={h.highlights} />
          </li>
        ))}
      </ul>
      {!all && g.hits.length > SHOWN && (
        <Button size="sm" variant="ghost" onClick={() => setAll(true)}>
          {sr.more(g.hits.length - SHOWN)}
        </Button>
      )}
    </article>
  )
}

/** Extended mode: what the index holds, its folders, add/remove a folder, rebuild. */
function IndexPanel({ status, reload }: { status: IndexStatus; reload: () => void }) {
  const [path, setPath] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const act = async (f: () => Promise<unknown>) => {
    setBusy(true)
    setError(null)
    try {
      await f()
      reload()
    } catch (e) {
      setError(commandError(e))
    } finally {
      setBusy(false)
    }
  }
  const add = (e: FormEvent) => {
    e.preventDefault()
    if (!path.trim()) return
    void act(async () => {
      await invoke('index_add_root', { path: path.trim() })
      setPath('')
    })
  }
  return (
    <Section
      title={sr.indexTitle}
      aside={sr.state(status)}
      data-testid="index-panel"
    >
      <div className="lh-card flex flex-col gap-3 p-4">
        <div className="between text-small text-fg-2">
          <span className="tabular">{sr.stats(status)}</span>
          <Button size="sm" disabled={busy || status.state === 'indexing'} onClick={() => act(() => invoke('index_rebuild'))}>
            {status.state === 'indexing' ? sr.rebuilding : sr.rebuild}
          </Button>
        </div>
        <h3 className="t-section m-0">{sr.roots}</h3>
        <ul className="m-0 flex list-none flex-col gap-1 p-0" aria-label={sr.roots}>
          {status.roots.map((r) => (
            <li key={r.path} className="between gap-2 text-small">
              <span className="min-w-0 truncate" title={r.path}>
                <Icon name="folder" size={12} className="mr-1 inline align-[-1px]" aria-hidden />
                {r.path}
              </span>
              <span className="flex shrink-0 items-center gap-2 text-fg-2">
                <span>{r.source === 'project' ? sr.fromProject(r.project_name) : sr.fromSettings}</span>
                <span className="tabular">{r.exists ? sr.files(r.files) : sr.noFolder}</span>
                {r.source === 'settings' && (
                  <Button
                    size="sm"
                    variant="ghost"
                    aria-label={sr.removeRoot(r.path)}
                    disabled={busy}
                    onClick={() => act(() => invoke('index_remove_root', { path: r.path }))}
                  >
                    <Icon name="close" size={12} aria-hidden />
                  </Button>
                )}
              </span>
            </li>
          ))}
        </ul>
        <form className="flex gap-2" onSubmit={add}>
          <label className="sr-only" htmlFor="index-root">
            {sr.addRootLabel}
          </label>
          <Input id="index-root" value={path} onChange={(e) => setPath(e.target.value)} placeholder={sr.addRootPh} />
          <Button type="submit" disabled={busy || !path.trim()}>
            {sr.add}
          </Button>
        </form>
        {error && <ErrorLine text={error} />}
        {status.recent_errors.length > 0 && (
          <details className="text-small">
            <summary>
              {sr.errors}: {status.errors}
            </summary>
            <ul className="mt-1">
              {status.recent_errors.map((e) => (
                <li key={e.path} className="text-fg-2">
                  {e.path}: {e.error}
                </li>
              ))}
            </ul>
          </details>
        )}
      </div>
    </Section>
  )
}

/**
 * Search (spec: desktop-search): documents of the projects and chosen folders by words, hits
 * grouped by file with exact locators; open the file or show it in Finder. Extended mode adds
 * the index status and its folders.
 */
export function SearchPage({ query: initial = '' }: { query?: string }) {
  const [text, setText] = useState(initial)
  const [query, setQuery] = useState(initial)
  const [kind, setKind] = useState<string>('')
  const [project, setProject] = useState<string>('')
  const [result, setResult] = useState<(SearchResponse & { key: string }) | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [seen, setSeen] = useState(initial)
  const status = useLoad(() => invoke('index_status'))
  const { data: workspaces } = useLoad(() => invoke('workspaces_list').catch(() => [] as Workspace[]))
  const input = useRef<HTMLInputElement>(null)
  const projects = new Map((workspaces ?? []).map((w) => [w.id, w.name]))

  // the route query (⌘K «Искать в документах») replaces the field
  if (initial !== seen) {
    setSeen(initial)
    setText(initial)
    setQuery(initial)
  }
  const key = `${query}|${kind}|${project}`
  const busy = !!query && result?.key !== key

  useEffect(() => {
    input.current?.focus()
  }, [])

  // typing searches after a short pause
  useEffect(() => {
    const id = setTimeout(() => setQuery(text.trim()), 300)
    return () => clearTimeout(id)
  }, [text])

  useEffect(() => {
    if (!query) return
    let live = true
    invoke('search_query', { query, project: project || null, kinds: kind ? [kind] : [] }).then(
      (r) => {
        if (!live) return
        setResult({ ...r, key: `${query}|${kind}|${project}` })
        setError(null)
      },
      (e) => live && setError(commandError(e)),
    )
    return () => {
      live = false
    }
  }, [query, kind, project])

  // while the index builds, refresh its status
  const indexing = status.data?.state === 'indexing'
  useEffect(() => {
    if (!indexing) return
    const id = setInterval(status.reload, 1000)
    return () => clearInterval(id)
  }, [indexing, status.reload])

  const submit = (e: FormEvent) => {
    e.preventDefault()
    const q = text.trim()
    setQuery(q)
    navigate({ page: 'search', query: q || undefined })
  }

  const s = status.data
  return (
    <Page title={sr.title} lead={sr.lead} wide>
      <form className="flex flex-col gap-3" onSubmit={submit} role="search" aria-label={sr.title}>
        <div className="flex gap-2">
          <label htmlFor="search-q" className="sr-only">
            {sr.label}
          </label>
          <Input
            id="search-q"
            ref={input}
            type="search"
            value={text}
            onChange={(e) => setText(e.target.value)}
            placeholder={sr.placeholder}
            autoComplete="off"
          />
          <Button type="submit" variant="primary">
            {sr.submit}
          </Button>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <div className="seg" role="group" aria-label={sr.kindsLabel}>
            {['', ...KINDS].map((k) => (
              <button
                key={k || 'all'}
                type="button"
                aria-pressed={kind === k}
                onClick={() => setKind(k)}
              >
                {k ? sr.kind(k) : sr.allKinds}
              </button>
            ))}
          </div>
          {(workspaces?.length ?? 0) > 0 && (
            <NativeSelect value={project} onChange={(e) => setProject(e.target.value)} aria-label={sr.projectLabel}>
              <option value="">{sr.allProjects}</option>
              {workspaces!.map((w) => (
                <option key={w.id} value={w.id}>
                  {w.name}
                </option>
              ))}
            </NativeSelect>
          )}
        </div>
      </form>
      {error && <ErrorLine text={error} />}
      {status.error && <ErrorLine text={status.error} />}
      {!query && s && (
        <p className="m-0 text-small text-fg-2">
          {s.files ? `${sr.hint} ${sr.inIndex(s.files, s.roots.filter((r) => r.exists).length)}` : sr.emptyIndex}
        </p>
      )}
      {result && query && (
        <p className="m-0 text-small text-fg-2" role="status" aria-busy={busy}>
          {result.groups.length ? sr.found(result.groups.length, result.took_ms) : sr.nothing}
          {result.indexing && ` ${sr.indexing}`}
        </p>
      )}
      {result && result.groups.length > 0 && (
        <div className="flex flex-col gap-3" role="list" aria-label={sr.results}>
          {result.groups.map((g) => (
            <div role="listitem" key={g.path}>
              <ResultGroup g={g} projects={projects} onError={setError} />
            </div>
          ))}
        </div>
      )}
      <Extended>{s && <IndexPanel status={s} reload={status.reload} />}</Extended>
    </Page>
  )
}
