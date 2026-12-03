import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from 'react'
import { useData } from '@/app/data'
import { navigate } from '@/app/route'
import { Extended } from '@/app/mode'
import { ApprovalCard } from '@/components/lh/approval-card'
import { Icon } from '@/components/lh/icons'
import { MessageBubble } from '@/components/lh/message-bubble'
import { ToolCallLine } from '@/components/lh/tool-call-line'
import { Button } from '@/components/ui/button'
import { Kbd } from '@/components/ui/kbd'
import { Badge } from '@/components/ui/badge'
import { follow, invoke, unfollow, type ComposerCommands, type StreamItem, type Thread } from '@/lib/api'
import { useBox } from '@/lib/box'
import { errorText, modelOptions } from '@/lib/chat/format'
import { ch } from '@/lib/chat/threads'
import { humanError } from '@/lib/errors'
import { toolName } from '@/lib/tools'
import { ErrorNotice } from '@/components/lh/error-notice'
import { startThread } from '@/lib/chat/quickask'
import * as stream from '@/lib/chat/stream'
import { approval, toolCall, wireDecision } from '@/lib/chat/view-models'
import { findProject } from '@/lib/chat/composer'
import type { Decision } from '@/lib/types'
import { cn } from '@/lib/utils'
import { t } from '@/strings'
import { UsedFacts } from './used-facts'
import { Composer, ProjectPicker, type Outgoing, type ProjectChoice } from './composer'
import { ProjectChip, RenameInput, ThreadList, ThreadMenu, useThreadActions, useWorkspaces } from './chat-threads'
import { Plus } from 'lucide-react'

/** Extraction runs after a turn finishes; look at the review queue again a moment later. */
const BADGE_AFTER_TURN_MS = [500, 4_000]

interface Props {
  /** The chat page is shown (it stays mounted, following its thread, while hidden). */
  active: boolean
  threadId?: string
  /** Scroll to and highlight this event (a fact's source link). */
  focusSeq?: number
  /** A new chat starts in this workspace project (`#/chat/new/<id>`). */
  newIn?: string
  /** The list shows the archive (`#/chat/archive`). */
  archive?: boolean
}

/**
 * Main window chat (desktop-app "Main window chat", "Approval cards"; memory-ui "Memory usage
 * in chat"): the transcript of one thread as it streams, tool-call lines, approval cards,
 * Stop, the model picker. Same behaviour as the legacy `main.js`.
 */
export function ChatPage({ active, threadId, focusSeq, newIn, archive = false }: Props) {
  const data = useData()
  const { fail, setBanner, refreshThreads, refreshPending } = data
  const [v, view, version] = useBox(() => stream.initial(null))
  const [model, setModel] = useState('')
  const [sending, setSending] = useState(false)
  /** `/` commands and tools (composer-context), reloaded when the chat is shown. */
  const [catalog, setCatalog] = useState<ComposerCommands | null>(null)
  /** Results of built-in commands: local messages, not journaled. */
  const [notes, setNotes] = useState<{ key: number; threadId: string | null; text: string }[]>([])
  /** The project chosen before the thread exists. */
  const [pendingProject, setPendingProject] = useState<ProjectChoice | null>(null)
  const noteKey = useRef(0)
  const [deciding, setDeciding] = useState<ReadonlySet<string>>(new Set())
  /** The event a source link asked for (the thread it belongs to, and its seq). */
  const [focus, setFocus] = useState<{ threadId: string; seq: number } | null>(null)
  const scrolledTo = useRef<number | null>(null)
  const workspaces = useWorkspaces()
  const actions = useThreadActions()
  const [renaming, setRenaming] = useState(false)
  /** The open thread when the shell's list lacks it (an archived thread). */
  const [extra, setExtra] = useState<Thread | null>(null)
  const box = useRef<HTMLDivElement>(null)
  const atBottom = useRef(true)

  // One handler per followed thread: items of a thread the window left are ignored.
  const onItemFor = useCallback(
    (id: string) => (item: StreamItem) => {
      const v = view.get()
      if (v.threadId !== id) return
      if (item.event && item.event.seq <= v.lastSeq) return
      const wasRunning = stream.running(v)
      stream.apply(v, item)
      if (item.event?.type === 'turn_failed') {
        setBanner({ text: errorText(item.event.class as string, item.event.message), warn: false })
      } else if (item.reconnecting) {
        setBanner({ text: t.reconnecting, warn: true })
      } else if (item.event) {
        setBanner((b) => (b?.warn ? null : b))
      }
      // the title bar's «Нужно решение» follows the thread status
      if (item.event?.type === 'approval_requested' || item.event?.type === 'approval_resolved') void refreshThreads()
      if (wasRunning && !stream.running(v)) {
        void refreshThreads()
        for (const ms of BADGE_AFTER_TURN_MS) setTimeout(() => void refreshPending(), ms)
      }
      view.changedSoon()
    },
    [view, setBanner, refreshThreads, refreshPending],
  )

  // Open the thread of the route (or a new chat). A route the window itself moved to after
  // starting a thread is already open.
  useEffect(() => {
    let live = true
    const v = view.get()
    if (!threadId) {
      if (v.threadId === null) return
      view.set(stream.initial(null))
      setBanner(null)
      void unfollow().catch(() => {})
      return
    }
    if (threadId === v.threadId && focusSeq === undefined) return
    void (async () => {
      setBanner(null)
      try {
        await unfollow()
        const events = await invoke('get_events', { threadId, after: 0 })
        if (!live) return
        setFocus(focusSeq === undefined ? null : { threadId, seq: focusSeq })
        scrolledTo.current = null
        atBottom.current = true
        view.set(stream.fromEvents(threadId, events))
        await follow(threadId, view.get().lastSeq, onItemFor(threadId))
        void refreshThreads()
      } catch (e) {
        if (live) fail(e)
      }
    })()
    return () => {
      live = false
    }
  }, [view, threadId, focusSeq, onItemFor, fail, refreshThreads, setBanner])

  const running = stream.running(v)

  // A chat started from a project inherits it (`#/chat/new/<id>`); a plain new chat has none.
  const pendingKey = threadId ? '#' : (newIn ?? '')
  const [pendingFor, setPendingFor] = useState(pendingKey)
  if (pendingKey !== pendingFor) {
    setPendingFor(pendingKey)
    if (!threadId) setPendingProject(newIn ? { workspace: { id: newIn, name: '' }, outcome: null } : null)
  }

  // An archived thread is not in the shell's list: look it up in the archive.
  const listed = data.threads?.find((th) => th.id === v.threadId)
  useEffect(() => {
    if (!v.threadId || listed) return
    const id = v.threadId
    let live = true
    invoke('threads_query', { query: { archived: true } })
      .then((l) => live && setExtra(l.find((x) => x.id === id) ?? null))
      .catch(() => {})
    return () => {
      live = false
    }
  }, [v.threadId, listed, data.threads])

  useEffect(() => {
    if (!active) return
    let live = true
    invoke('composer_commands')
      .then((c) => live && setCatalog(c))
      .catch(() => live && setCatalog({ commands: [], tools: [] }))
    return () => {
      live = false
    }
  }, [active])

  // Keep the newest text in view while it streams, unless the user scrolled up; after a
  // source link, scroll to the event and highlight it.
  const seqs = v.entries.flatMap((e) => ('seq' in e && typeof e.seq === 'number' ? [e.seq] : []))
  const highlight =
    focus && focus.threadId === v.threadId ? (seqs.filter((x) => x <= focus.seq).at(-1) ?? seqs[0] ?? null) : null

  useLayoutEffect(() => {
    const el = box.current
    if (!el) return
    if (highlight !== null && scrolledTo.current !== highlight) {
      scrolledTo.current = highlight
      el.querySelector(`[data-seq="${highlight}"]`)?.scrollIntoView({ block: 'center' })
      return
    }
    if (atBottom.current && highlight === null) el.scrollTop = el.scrollHeight
  }, [version, highlight, active])

  const onScroll = () => {
    const el = box.current
    if (el) atBottom.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40
  }

  const send = async (o: Outgoing): Promise<boolean> => {
    if (sending) return false
    const m = model || null
    setSending(true)
    try {
      const extras = { toolHint: o.toolHint, contextRefs: o.refs }
      if (v.threadId) {
        await invoke('send_message', { threadId: v.threadId, text: o.text, model: m, ...extras })
      } else {
        // create → follow → send: the first answer streams from its first delta
        const sent = await startThread(
          o.text,
          m,
          invoke,
          async (id) => {
            await unfollow()
            view.set(stream.initial(id))
            await follow(id, 0, onItemFor(id))
          },
          { ...extras, projectId: pendingProject?.outcome?.id ?? null, workspaceId: pendingProject?.workspace?.id ?? null },
        )
        setPendingProject(null)
        navigate({ page: 'chat', threadId: sent.thread.id })
      }
      setBanner(null)
      atBottom.current = true
      await refreshThreads()
      return true
    } catch (e) {
      fail(e)
      return false
    } finally {
      setSending(false)
    }
  }

  const note = (text: string) => {
    noteKey.current += 1
    const key = noteKey.current
    setNotes((n) => [...n, { key, threadId: view.get().threadId, text }])
    atBottom.current = true
  }

  /** Link the thread: the workspace project first, then the outcome. */
  const setProject = async (p: ProjectChoice) => {
    const id = view.get().threadId
    if (id) {
      if (p.workspace !== undefined) await invoke('set_thread_workspace', { threadId: id, workspaceId: p.workspace?.id ?? null })
      // clearing an outcome the thread does not have is skipped
      const had = data.threads?.find((th) => th.id === id)?.project_id
      if (p.outcome !== undefined && (p.outcome || had))
        await invoke('set_thread_project', { threadId: id, projectId: p.outcome?.id ?? null })
      await refreshThreads()
    } else {
      setPendingProject((old) => {
        const next = { ...old, ...p }
        return next.workspace || next.outcome ? next : null
      })
    }
  }

  /** Built-in commands run here, without the model (composer-context, "Command menu"). */
  const runCommand = async (name: string, args: string, o: Outgoing) => {
    const usage = catalog?.commands.find((c) => c.name === name)
    const needArgs = Boolean(usage?.args?.startsWith('<'))
    try {
      if (needArgs && !args) {
        note(t.cmdUsage(`/${name} ${usage?.args ?? ''}`))
        return
      }
      const threadId = view.get().threadId
      switch (name) {
        case 'capture': {
          const it = await invoke('inbox_capture', { text: args })
          note(t.cmdCaptured(it.text))
          void data.refreshInbox()
          break
        }
        case 'brief': {
          const b = await invoke('brief_today')
          note(b ? b.text : t.cmdNoBrief)
          break
        }
        case 'now': {
          const contexts = [...o.contexts, ...args.split(/\s+/).filter((w) => w.startsWith('@'))]
          const n = await invoke('tasks_now', { limit: 5, contexts })
          note(
            n.actions.length
              ? [t.cmdNowTitle, ...n.actions.map((a, i) => `${i + 1}. ${a.item.title}${a.reasons.length ? ` — ${a.reasons.join('; ')}` : ''}`)].join('\n')
              : t.cmdNowEmpty,
          )
          break
        }
        case 'remember': {
          if (!threadId) {
            note(t.cmdRememberNeedsThread)
            break
          }
          const c = await invoke('memory_propose', { threadId, text: args })
          note(t.cmdRemembered(c.text))
          void refreshPending()
          break
        }
        case 'model': {
          if (threadId) await invoke('set_thread_model', { threadId, model: args })
          setModel(args)
          note(t.cmdModel(args))
          await refreshThreads()
          break
        }
        case 'project': {
          const r = findProject(args, await invoke('projects_list'))
          if ('error' in r) {
            note(r.error === 'many' ? t.projectMany(args) : t.projectNotFound(args))
            break
          }
          await setProject({ outcome: r.project })
          note(t.projectSet(r.project?.outcome ?? null))
          break
        }
        default:
          note(t.cmdUsage(`/${name}`))
      }
    } catch (e) {
      fail(e)
    }
  }

  const stop = async () => {
    if (!v.threadId) return
    try {
      await invoke('stop', { threadId: v.threadId })
    } catch (e) {
      fail(e)
    }
  }

  const decide = useCallback(
    async (callId: string, d: Decision) => {
      const threadId = view.get().threadId
      if (!threadId) return
      setDeciding((s) => new Set(s).add(callId))
      try {
        await invoke('resolve_approval', { threadId, callId, decision: wireDecision(d) })
      } catch (e) {
        fail(e)
        setDeciding((s) => {
          const n = new Set(s)
          n.delete(callId)
          return n
        })
      }
    },
    [view, fail],
  )

  const lastPending = stream.pendingApprovals(v).at(-1)?.callId
  const thread = listed ?? (extra?.id === v.threadId ? extra : undefined)
  const baseModel = thread?.model || data.settings.default_model
  const defaultLabel = baseModel ? `${t.defaultModel} (${baseModel})` : t.defaultModel
  const project: ProjectChoice | null = thread
    ? {
        workspace: thread.workspace_id ? { id: thread.workspace_id, name: thread.workspace ?? '' } : null,
        outcome: thread.project_id ? { id: thread.project_id, outcome: thread.project ?? '' } : null,
      }
    : pendingProject
  const projectsOn = Boolean(catalog?.commands.some((c) => c.name === 'project'))
  const shownNotes = notes.filter((n) => n.threadId === v.threadId)
  const title = thread?.title
  const chosen = model || thread?.model || data.settings.default_model || ''
  const local = chosen.split('/')[0] === 'ollama'
  const totalTokens = Object.values(v.turns).reduce((n, x) => n + (x.inputTokens ?? 0) + (x.outputTokens ?? 0), 0)
  const last = v.entries.at(-1)
  const thinking = running && (!last || last.kind === 'user')

  // Consecutive tool calls of a turn are one activity line (prototype .activity).
  const blocks: (stream.Entry | stream.ToolEntry[])[] = []
  for (const e of v.entries) {
    const prev = blocks.at(-1)
    if (e.kind === 'tool' && Array.isArray(prev) && prev[0].turnId === e.turnId) prev.push(e)
    else blocks.push(e.kind === 'tool' ? [e] : e)
  }

  const chipId = thread ? (thread.workspace_id ?? null) : (pendingProject?.workspace?.id ?? null)
  const chipName = thread
    ? (thread.workspace ?? null)
    : pendingProject?.workspace
      ? pendingProject.workspace.name || workspaces.find((w) => w.id === pendingProject.workspace?.id)?.name || '…'
      : null
  const header = (
    <div className="chat-head">
      {renaming && thread ? (
        <div className="min-w-0 flex-1">
          <RenameInput
            value={thread.title ?? ''}
            onDone={(title) => {
              setRenaming(false)
              if (title !== null) void actions.rename(thread, title)
            }}
          />
        </div>
      ) : (
        <h1 className="ch-title">{title || t.emptyChatTitle}</h1>
      )}
      {thread?.archived_at && <Badge variant="outline">{ch.inArchive}</Badge>}
      <ProjectChip
        workspaceId={chipId}
        name={chipName}
        workspaces={workspaces}
        onPick={(w) =>
          thread ? void actions.move(thread, w) : void setProject({ workspace: w ? { id: w.id, name: w.name } : null }).catch(fail)
        }
      />
      <Extended>
        {totalTokens > 0 && <span className="text-small text-fg-2 tabular">{t.threadTokens(totalTokens)}</span>}
      </Extended>
      <span className="push" />
      <Button
        size="sm"
        aria-label={chipId ? ch.newChatSame : undefined}
        title={chipId ? ch.newChatSame : undefined}
        onClick={() => navigate(chipId ? { page: 'chat', newIn: chipId } : { page: 'chat' })}
      >
        <Plus aria-hidden className="size-3.5" strokeWidth={1.5} />
        {ch.newChat}
      </Button>
      {thread && (
        <ThreadMenu
          thread={thread}
          workspaces={workspaces}
          actions={actions}
          current={v.threadId}
          onRename={() => setRenaming(true)}
          label={ch.actionsHead}
        />
      )}
    </div>
  )

  return (
    <div className={cn('chat2', !active && 'hidden')}>
      <ThreadList current={v.threadId} archive={archive} workspaces={workspaces} />
      <div className="lh-chat" data-testid="chat">
        {header}
        {data.banner ? (
          <div
            role={data.banner.warn ? 'status' : 'alert'}
            className={cn(
              'border-b px-6 py-2 text-body',
              data.banner.warn
                ? 'border-warning-border bg-warning-bg text-warning-fg'
                : 'border-danger-border bg-danger-bg text-danger-fg',
            )}
          >
            {data.banner.text}
          </div>
        ) : (
          <div />
        )}
        <div ref={box} onScroll={onScroll} className="thread" role="log" aria-label={title || t.emptyChatTitle} aria-live="off">
          <div className="thread-in">
            {!thread && v.entries.length === 0 && (
              <div className="empty-chat">
                <h2 className="t-title">{ch.newIn(chipName)}</h2>
                <p className="text-fg-2">{chipName ? ch.newInLead(chipName) : t.emptyChatText}</p>
              </div>
            )}
            {blocks.map((b) => {
              if (Array.isArray(b)) {
                return b.length === 1 ? (
                  <div key={b[0].key} className="activity">
                    <ToolCallLine tool={toolCall(b[0])} />
                  </div>
                ) : (
                  <ActivityGroup key={b[0].key} tools={b} />
                )
              }
              const e = b
              const seqProps =
                'seq' in e && typeof e.seq === 'number'
                  ? {
                      'data-seq': e.seq,
                      'data-highlight': highlight === e.seq || undefined,
                    }
                  : {}
              const hl = 'seq' in e && highlight !== null && highlight === e.seq
              switch (e.kind) {
                case 'user':
                  return (
                    <div key={e.key} {...seqProps} className={cn(hl && 'rounded-md ring-2 ring-attention-border')}>
                      <MessageBubble role="user">{e.text}</MessageBubble>
                    </div>
                  )
                case 'assistant': {
                  const ids = stream.usedFacts(v, e)
                  const meta = stream.turnMeta(v, e)
                  const footer =
                    ids.length > 0 || meta || e.stopped || e.partial ? (
                      <div className="msg-meta">
                        {(e.stopped || e.partial) && <span>{e.stopped ? t.stopped : t.partial}</span>}
                        {ids.length > 0 && <UsedFacts ids={ids} onOpen={(factId) => navigate({ page: 'memory', factId })} />}
                        <Extended>
                          {meta && (
                            <span data-testid="turn-meta">
                              {[
                                meta.model,
                                meta.inputTokens !== null && meta.outputTokens !== null ? t.tokensInOut(meta.inputTokens, meta.outputTokens) : null,
                                meta.ms !== null ? t.seconds(meta.ms) : null,
                              ]
                                .filter(Boolean)
                                .join(' · ')}
                            </span>
                          )}
                        </Extended>
                      </div>
                    ) : null
                  return (
                    <div key={e.key} {...seqProps} className={cn(hl && 'rounded-md ring-2 ring-attention-border')}>
                      <MessageBubble role="assistant" streaming={e.streaming} after={footer}>
                        {e.text}
                      </MessageBubble>
                    </div>
                  )
                }
                case 'approval':
                  return (
                    <ApprovalCard
                      key={e.key}
                      approval={approval(e)}
                      onDecide={decide}
                      busy={deciding.has(e.callId)}
                      autoFocus={active && e.callId === lastPending}
                    />
                  )
                case 'error':
                  return (
                    <div key={e.key} className="msg text-danger-fg" data-testid="turn-error">
                      <ErrorNotice error={humanError(e.errorClass, e.message)} />
                    </div>
                  )
                case 'stopped':
                  return (
                    <p key={e.key} className="msg text-small text-fg-2" data-testid="turn-stopped">
                      {t.stopped}
                    </p>
                  )
                default:
                  return null
              }
            })}
            {shownNotes.map((n) => (
              <div key={`note-${n.key}`} className="msg" role="status" data-testid="local-note">
                <MessageBubble role="assistant" after={<div className="msg-meta">{t.composerLocal}</div>}>
                  {n.text}
                </MessageBubble>
              </div>
            ))}
            {thinking && (
              <div className="msg">
                <span className="thinking" role="status">
                  <span className="dot active" aria-hidden />
                  {t.thinking}
                </span>
              </div>
            )}
          </div>
        </div>
        <div className="composer-wrap">
          <Composer
            threadId={v.threadId}
            model={chosen || null}
            catalog={catalog}
            disabled={sending}
            onSend={send}
            onCommand={runCommand}
            onEscape={running ? () => void stop() : undefined}
            bar={
              <div className="composer-bar">
                <span className={local ? 'dot local' : 'dot cloud'} aria-hidden />
                <select className="select-lite" aria-label={t.model} value={model} onChange={(e) => setModel(e.target.value)}>
                  <option value="">{defaultLabel}</option>
                  {modelOptions(data.models).map((o) => (
                    <option key={o.value} value={o.value}>
                      {o.label}
                    </option>
                  ))}
                </select>
                <ProjectPicker current={project} outcomes={projectsOn} onPick={(p) => void setProject(p).catch(fail)} />
                <span className="push" />
                {running ? (
                  <Button type="button" onClick={stop} aria-keyshortcuts="Escape">
                    <Icon name="stop" size={12} />
                    {t.stop} <Kbd aria-hidden>Esc</Kbd>
                  </Button>
                ) : (
                  <Button type="submit" variant="primary" disabled={sending} aria-label={t.send} aria-keyshortcuts="Enter">
                    <Icon name="send" size={14} strokeWidth={1.8} />
                    <Kbd aria-hidden className="border-on-accent/40 bg-transparent text-on-accent">
                      ⏎
                    </Kbd>
                  </Button>
                )}
              </div>
            }
          />
        </div>
      </div>
    </div>
  )
}

/** Several tool calls of one turn: one collapsed line «Искал в памяти · Прочитал файл — 2 шага, 0,2 с». */
function ActivityGroup({ tools }: { tools: stream.ToolEntry[] }) {
  const [open, setOpen] = useState(false)
  const id = useId()
  const busy = tools.find((x) => x.status === 'running' || x.status === 'awaiting_approval')
  const labels = [...new Set(tools.map((x) => toolName(x.tool)))]
  const ms = tools.reduce((n, x) => n + (x.durationMs ?? 0), 0)
  const summary = `${labels.slice(0, 3).join(' · ')}${labels.length > 3 ? ' …' : ''} — ${t.steps(tools.length)}${ms ? `, ${t.seconds(ms)}` : ''}`
  return (
    <div className="activity" data-testid="activity">
      <button type="button" aria-expanded={open} aria-controls={open ? id : undefined} onClick={() => setOpen((o) => !o)}>
        {busy ? <span className="dot active" aria-hidden /> : <span className="chev" aria-hidden>▸</span>}
        <span>{busy ? `${t.working} ${summary}` : summary}</span>
      </button>
      {open && (
        <div id={id} className="steps">
          {tools.map((x) => (
            <ToolCallLine key={x.key} tool={toolCall(x)} />
          ))}
        </div>
      )}
    </div>
  )
}
