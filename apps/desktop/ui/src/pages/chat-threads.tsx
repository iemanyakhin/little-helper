import { Archive, ArrowLeft, Folder, MessageSquare, MoreHorizontal, Pin, Plus } from 'lucide-react'
import { useCallback, useEffect, useState, type FormEvent, type ReactNode } from 'react'
import { useData } from '@/app/data'
import { Extended, useMode } from '@/app/mode'
import { navigate } from '@/app/route'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { Input } from '@/components/ui/input'
import { Kbd } from '@/components/ui/kbd'
import { NativeSelect } from '@/components/ui/native-select'
import { toast } from '@/components/ui/toast'
import { invoke, type Thread } from '@/lib/api'
import { ch, groupThreads, isTelegram, NO_PROJECT, whenShort, type ThreadChange, type ThreadQuery } from '@/lib/chat/threads'
import type { Workspace } from '@/lib/workspaces'

// The thread list beside the chat, the «…» menu, the header's project chip (change
// add-chat-organization; prototype v2 chat.html). Simple mode: the list and «Новый чат»;
// every other action is in «…».

/** How long the «Удалено · Отменить» toast stays. */
export const UNDO_MS = 8_000

/** Workspace projects for groups, «Переместить» and the chip ([] when unavailable). */
export function useWorkspaces(): Workspace[] {
  const [list, setList] = useState<Workspace[]>([])
  const { threads } = useData()
  // a project created elsewhere shows up with the next thread list refresh
  useEffect(() => {
    let live = true
    invoke('workspaces_list')
      .then((w) => live && setList(w))
      .catch(() => live && setList([]))
    return () => {
      live = false
    }
  }, [threads])
  return list
}

const titleOf = (t: Thread) => t.title || '—'

/** The «…» actions with their toasts; every change refreshes the thread lists. */
export function useThreadActions(onChanged?: () => void) {
  const { refreshThreads, fail, threads } = useData()
  const after = useCallback(async () => {
    await refreshThreads()
    onChanged?.()
  }, [refreshThreads, onChanged])
  const update = useCallback(
    async (t: Thread, change: ThreadChange) => {
      const r = await invoke('thread_update', { threadId: t.id, change })
      await after()
      return r
    },
    [after],
  )
  const run = useCallback(
    async (f: () => Promise<unknown>) => {
      try {
        await f()
      } catch (e) {
        fail(e)
      }
    },
    [fail],
  )
  return {
    rename: (t: Thread, title: string) =>
      run(async () => {
        const prev = t.title ?? ''
        const v = title.trim()
        if (!v || v === prev) return
        await update(t, { title: v })
        toast({ title: ch.renamed, action: prev ? { label: ch.undo, onClick: () => void run(() => update(t, { title: prev })) } : undefined, duration: UNDO_MS })
      }),
    move: (t: Thread, ws: Workspace | null) =>
      run(async () => {
        const prev = t.workspace_id ?? ''
        if ((ws?.id ?? '') === prev) return
        await update(t, { workspaceId: ws?.id ?? '' })
        toast({ title: ch.moved(ws?.name ?? null), action: { label: ch.undo, onClick: () => void run(() => update(t, { workspaceId: prev })) }, duration: UNDO_MS })
      }),
    pin: (t: Thread) =>
      run(async () => {
        await update(t, { pinned: !t.pinned })
        toast({ title: t.pinned ? ch.unpinnedToast : ch.pinnedToast(titleOf(t)) })
      }),
    archive: (t: Thread) =>
      run(async () => {
        await update(t, { archived: true })
        toast({
          title: ch.archived(titleOf(t)),
          action: { label: ch.undo, onClick: () => void run(() => update(t, { archived: false, pinned: t.pinned })) },
          duration: UNDO_MS,
        })
      }),
    unarchive: (t: Thread) =>
      run(async () => {
        await update(t, { archived: false })
        toast({ title: ch.unarchived(titleOf(t)) })
      }),
    remove: (t: Thread, current: string | null) =>
      run(async () => {
        await invoke('thread_delete', { threadId: t.id })
        const wasCurrent = current === t.id
        if (wasCurrent) {
          const next = threads?.find((x) => x.id !== t.id)
          navigate(next ? { page: 'chat', threadId: next.id } : { page: 'chat' })
        }
        await after()
        toast({
          title: ch.deleted,
          description: `«${titleOf(t)}»`,
          duration: UNDO_MS,
          action: {
            label: ch.undo,
            onClick: () =>
              void run(async () => {
                await invoke('thread_restore', { threadId: t.id })
                await after()
                if (wasCurrent) navigate({ page: 'chat', threadId: t.id })
              }),
          },
        })
      }),
  }
}

export type ThreadActions = ReturnType<typeof useThreadActions>

/** The «…» menu of a thread: rename, move, pin, archive, delete (archived: return, delete). */
export function ThreadMenu({
  thread: t,
  workspaces,
  actions,
  current,
  onRename,
  label,
  className,
}: {
  thread: Thread
  workspaces: Workspace[]
  actions: ThreadActions
  current: string | null
  onRename: () => void
  label?: string
  className?: string
}) {
  const archived = Boolean(t.archived_at)
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="ghost" size="icon" className={className} aria-label={label ?? ch.actions(titleOf(t))}>
          <MoreHorizontal aria-hidden className="size-4" strokeWidth={1.5} />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent>
        {archived ? (
          <DropdownMenuItem onSelect={() => void actions.unarchive(t)}>{ch.unarchive}</DropdownMenuItem>
        ) : (
          <>
            <DropdownMenuItem onSelect={onRename}>{ch.rename}</DropdownMenuItem>
            <DropdownMenuSub>
              <DropdownMenuSubTrigger>{ch.move}</DropdownMenuSubTrigger>
              <DropdownMenuSubContent>
                <ProjectChoices thread={t} workspaces={workspaces} onPick={(w) => void actions.move(t, w)} />
              </DropdownMenuSubContent>
            </DropdownMenuSub>
            <DropdownMenuItem onSelect={() => void actions.pin(t)}>{t.pinned ? ch.unpin : ch.pin}</DropdownMenuItem>
            <DropdownMenuItem onSelect={() => void actions.archive(t)}>{ch.toArchive}</DropdownMenuItem>
          </>
        )}
        <DropdownMenuSeparator />
        <DropdownMenuItem variant="danger" onSelect={() => void actions.remove(t, current)}>
          {ch.remove}
          <span className="ml-auto pl-4 text-small text-fg-2">{ch.removeHint}</span>
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

/** Projects as radio items, «Без проекта» last. */
function ProjectChoices({ thread, workspaces, onPick }: { thread: { workspace_id?: string | null } | null; workspaces: Workspace[]; onPick: (w: Workspace | null) => void }) {
  const value = thread?.workspace_id ?? NO_PROJECT
  return (
    <>
      <DropdownMenuLabel>{ch.moveTitle}</DropdownMenuLabel>
      <DropdownMenuRadioGroup value={value} onValueChange={(v) => onPick(v === NO_PROJECT ? null : (workspaces.find((w) => w.id === v) ?? null))}>
        {workspaces.map((w) => (
          <DropdownMenuRadioItem key={w.id} value={w.id}>
            {w.name}
          </DropdownMenuRadioItem>
        ))}
        <DropdownMenuRadioItem value={NO_PROJECT}>{ch.noProject}</DropdownMenuRadioItem>
      </DropdownMenuRadioGroup>
    </>
  )
}

/** The header chip: the thread's project; a click changes it. */
export function ProjectChip({
  workspaceId,
  name,
  workspaces,
  onPick,
}: {
  workspaceId: string | null
  name: string | null
  workspaces: Workspace[]
  onPick: (w: Workspace | null) => void
}) {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button type="button" className="proj-chip" title={ch.chipTitle} aria-label={`${ch.chipMenu}: ${name ?? ch.noProject}`}>
          {workspaceId ? <Folder aria-hidden /> : <MessageSquare aria-hidden />}
          {name ?? ch.noProject}
          <span aria-hidden>▾</span>
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start">
        <ProjectChoices thread={{ workspace_id: workspaceId }} workspaces={workspaces} onPick={onPick} />
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

/** An inline title editor: Enter saves, Esc cancels. */
export function RenameInput({ value, onDone }: { value: string; onDone: (title: string | null) => void }) {
  const [v, setV] = useState(value)
  const submit = (e: FormEvent) => {
    e.preventDefault()
    onDone(v)
  }
  return (
    <form onSubmit={submit} className="p-0.5">
      <Input
        autoFocus
        value={v}
        aria-label={ch.renameLabel}
        onChange={(e) => setV(e.target.value)}
        onFocus={(e) => e.currentTarget.select()}
        onKeyDown={(e) => {
          if (e.key === 'Escape') {
            e.preventDefault()
            onDone(null)
          }
        }}
        onBlur={() => onDone(v)}
      />
    </form>
  )
}

/** The list beside the chat: «Новый чат», search, project filter (Extended), groups, archive. */
export function ThreadList({ current, archive: archiveRoute, workspaces }: { current: string | null; archive: boolean; workspaces: Workspace[] }) {
  const data = useData()
  // the archive view stays while its threads are opened; `#/chat/archive` turns it on
  const [archive, setArchive] = useState(archiveRoute)
  const [archiveWas, setArchiveWas] = useState(archiveRoute)
  if (archiveRoute !== archiveWas) {
    setArchiveWas(archiveRoute)
    if (archiveRoute) setArchive(true)
  }
  const [mode] = useMode()
  const [q, setQ] = useState('')
  const [filter, setFilter] = useState<string>('all')
  const [found, setFound] = useState<{ key: string; list: Thread[] } | null>(null)
  const [archived, setArchived] = useState<number | null>(null)
  const [renaming, setRenaming] = useState<string | null>(null)
  const [version, setVersion] = useState(0)
  const actions = useThreadActions(useCallback(() => setVersion((n) => n + 1), []))
  const query = q.trim()
  const filtered = mode === 'extended' && filter !== 'all'
  const local = archive || query !== '' || filtered

  // archive, search and the filter ask the daemon; the plain list is the shell's
  const qy: ThreadQuery = { archived: archive || undefined, q: query || undefined, project: filtered ? filter : undefined }
  const key = JSON.stringify(qy)
  useEffect(() => {
    if (!local) return
    let live = true
    const timer = setTimeout(
      () =>
        invoke('threads_query', { query: JSON.parse(key) as ThreadQuery })
          .then((l) => live && setFound({ key, list: l }))
          .catch((e) => live && data.fail(e)),
      query ? 150 : 0,
    )
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [local, key, query, data.threads, version, data])

  useEffect(() => {
    let live = true
    invoke('threads_query', { query: { archived: true } })
      .then((l) => live && setArchived(l.length))
      .catch(() => live && setArchived(null))
    return () => {
      live = false
    }
  }, [data.threads, version])

  const list = local ? (found?.key === key ? found.list : null) : data.threads
  const newChat = (ws: string | null) => navigate(ws ? { page: 'chat', newIn: ws } : { page: 'chat' })

  const row = (t: Thread, showProject: boolean) =>
    renaming === t.id ? (
      <RenameInput
        key={t.id}
        value={t.title ?? ''}
        onDone={(title) => {
          setRenaming(null)
          if (title !== null) void actions.rename(t, title)
        }}
      />
    ) : (
      <div key={t.id} className="thread-row" data-testid="thread-row">
        <a className="thread-item" href={`#/chat/${encodeURIComponent(t.id)}`} aria-current={t.id === current ? 'page' : undefined}>
          <span className="tt">
            {t.pinned && (
              <>
                <Pin aria-hidden className="size-3 flex-none" strokeWidth={1.5} />
                <span className="sr-only">{ch.pinnedMark}</span>
              </>
            )}
            <span>{titleOf(t)}</span>
            {isTelegram(t) && (
              <span className="tg-badge" title={ch.telegramHint}>
                {ch.telegram}
              </span>
            )}
            {t.status === 'waiting_approval' && (
              <span className="count attn" title={ch.needsDecision}>
                <span aria-hidden>!</span>
                <span className="sr-only">{ch.needsDecision}</span>
              </span>
            )}
          </span>
          {t.snippet && <small className="snip">{t.snippet}</small>}
          <small>
            {showProject ? `${t.workspace ?? ch.noProject} · ` : ''}
            {whenShort(t.updated_at)}
            {mode === 'extended' && (t.last_model || t.model) ? ` · ${t.last_model || t.model}` : ''}
          </small>
        </a>
        <ThreadMenu className="tmore" thread={t} workspaces={workspaces} actions={actions} current={current} onRename={() => setRenaming(t.id)} />
      </div>
    )

  let body: ReactNode
  if (!list) body = <p className="m-0 p-2 text-small text-fg-2">…</p>
  else if (!list.length)
    body = <p className="m-0 p-2 text-small text-fg-2">{query ? ch.nothingFound(query) : archive ? ch.archiveEmpty : ch.empty}</p>
  else if (archive || query) body = <div className="mt-2">{list.map((t) => row(t, true))}</div>
  else {
    const { pinned, groups } = groupThreads(list, workspaces)
    body = (
      <>
        {pinned.length > 0 && (
          <section className="tgroup" aria-label={ch.pinned}>
            <h2 className="tg-head">
              <span>{ch.pinned}</span>
            </h2>
            {pinned.map((t) => row(t, true))}
          </section>
        )}
        {groups.map((g) => (
          <section key={g.id ?? NO_PROJECT} className="tgroup" aria-label={g.name}>
            <h2 className="tg-head">
              <span className="truncate">{g.name}</span>
              <Button variant="ghost" size="icon" className="tg-add" aria-label={ch.newChatIn(g.name)} title={ch.newChatIn(g.name)} onClick={() => newChat(g.id)}>
                <Plus aria-hidden className="size-3" strokeWidth={1.5} />
              </Button>
            </h2>
            {g.threads.map((t) => row(t, false))}
          </section>
        ))}
      </>
    )
  }

  return (
    <aside className="threads" aria-label={ch.list}>
      <Button variant="primary" size="sm" className="mb-2 w-full" onClick={() => newChat(filtered && filter !== NO_PROJECT ? filter : null)}>
        <Plus aria-hidden className="size-3.5" strokeWidth={1.5} />
        {ch.newChat}
        <Kbd aria-hidden className="border-on-accent/40 bg-transparent text-on-accent">
          ⌘N
        </Kbd>
      </Button>
      <form role="search" onSubmit={(e) => e.preventDefault()}>
        <Input value={q} onChange={(e) => setQ(e.target.value)} placeholder={ch.search} aria-label={ch.searchLabel} autoComplete="off" className="mb-2 w-full" />
      </form>
      <Extended>
        <NativeSelect className="mb-2 w-full [&>select]:w-full" aria-label={ch.filter} value={filter} onChange={(e) => setFilter(e.target.value)}>
          <option value="all">{ch.allProjects}</option>
          {workspaces.map((w) => (
            <option key={w.id} value={w.id}>
              {w.name}
            </option>
          ))}
          <option value={NO_PROJECT}>{ch.noProject}</option>
        </NativeSelect>
      </Extended>
      {archive && (
        <div className="tg-head">
          <Button
            variant="ghost"
            size="sm"
            className="-ml-2"
            onClick={() => {
              setArchive(false)
              if (archiveRoute) navigate({ page: 'chat', threadId: current ?? undefined })
            }}
          >
            <ArrowLeft aria-hidden className="size-3.5" strokeWidth={1.5} />
            {ch.allThreads}
          </Button>
          <h2 className="m-0 text-small font-medium">{ch.archiveTitle}</h2>
        </div>
      )}
      {body}
      {!archive && (
        <Button variant="ghost" size="sm" className="mt-3" onClick={() => setArchive(true)}>
          <Archive aria-hidden className="size-3.5" strokeWidth={1.5} />
          {ch.archive(archived)}
        </Button>
      )}
    </aside>
  )
}
