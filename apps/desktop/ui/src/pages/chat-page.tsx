import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from 'react'
import { useData } from '@/app/data'
import { navigate } from '@/app/route'
import { Extended } from '@/app/mode'
import { ApprovalCard } from '@/components/lh/approval-card'
import { Icon } from '@/components/lh/icons'
import { MessageBubble } from '@/components/lh/message-bubble'
import { SpeakButton, SpeechBar } from '@/components/lh/speak-button'
import { ToolCallLine } from '@/components/lh/tool-call-line'
import { Button } from '@/components/ui/button'
import { Kbd } from '@/components/ui/kbd'
import { Badge } from '@/components/ui/badge'
import { toast } from '@/components/ui/toast'
import { UNDO_TOAST_MS } from '@/lib/capture'
import { commandError } from '@/lib/chat/format'
import { follow, invoke, unfollow, type ComposerCommands, type StreamItem, type Thread } from '@/lib/api'
import { useBox } from '@/lib/box'
import { messageSource, speak, stopForNewMessage } from '@/lib/speech'
import { errorText, modelOptions } from '@/lib/chat/format'
import { ch } from '@/lib/chat/threads'
import { humanError } from '@/lib/errors'
import { toolName } from '@/lib/tools'
import { ErrorNotice } from '@/components/lh/error-notice'
import { startThread } from '@/lib/chat/quickask'
import * as stream from '@/lib/chat/stream'
import { approval, toolCall, wireDecision } from '@/lib/chat/view-models'
import { findProjectTarget } from '@/lib/chat/composer'
import type { Decision } from '@/lib/types'
import { cn } from '@/lib/utils'
import { t } from '@/strings'
import { UsedFacts } from './used-facts'
import { Composer, ProjectPicker, type Outgoing, type ProjectChoice } from './composer'
import { RenameInput, ThreadList, ThreadMenu, useThreadActions, useWorkspaces } from './chat-threads'
import { Plus } from 'lucide-react'

/** Speech source of an answer: stable across reloads (thread and journal seq). */
function answerSource(threadId: string | null, e: stream.AssistantEntry): string {
  return messageSource(`${threadId ?? 'new'}:${e.seq ?? `k${e.key}`}`)
}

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

  const activeRef = useRef(active)
  useEffect(() => {
    activeRef.current = active
  })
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
      // an action done while another screen is open: «Сделано · Отменить» as a toast
      const ev = item.event
      if (ev?.type === 'action_done' && !activeRef.current) {
        const undoId = typeof ev.undo_id === 'string' ? ev.undo_id : null
        toast({
          title: String(ev.summary ?? t.doneLabel),
          variant: 'success',
          duration: UNDO_TOAST_MS,
          action: undoId ? { label: t.undo, onClick: () => void undoAction(undoId) } : undefined,
        })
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
    // a new message stops reading aloud (add-tts)
    stopForNewMessage()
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

  /** The header chip: a thread moves to a workspace project like «…» → «Переместить». */
  const pickProject = async (p: ProjectChoice) => {
    if (!thread || p.workspace === undefined || p.outcome) return setProject(p)
    const ws = p.workspace ? (workspaces.find((w) => w.id === p.workspace!.id) ?? null) : null
    await actions.move(thread, ws)
    if (thread.project_id) await setProject({ outcome: null })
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
        case 'say': {
          if (args) {
            await speak(args, 'say')
            break
          }
          const answer = view
            .get()
            .entries.filter((x): x is stream.AssistantEntry => x.kind === 'assistant' && !x.streaming && x.text.trim() !== '')
            .at(-1)
          if (!answer) note(t.sayNoAnswer)
          else await speak(answer.text, answerSource(threadId, answer))
          break
        }
        case 'project': {
          // a workspace project (folder) first, as the project picker; outcomes after (#28)
          const r = findProjectTarget(args, workspaces, await invoke('projects_list').catch(() => []))
          if ('error' in r) {
            note(r.error === 'many' ? t.projectMany(args, r.names) : t.projectNotFound(args))
            break
          }
          if ('none' in r) {
            await setProject({ workspace: null, outcome: null })
            note(t.projectSet(null))
          } else if ('workspace' in r) {
            await setProject({ workspace: { id: r.workspace.id, name: r.workspace.name } })
            note(t.projectSet(r.workspace.name))
          } else {
            await setProject({ outcome: r.outcome })
            note(t.projectSet(r.outcome.outcome))
          }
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

  // Consecutive tool calls of a turn are one activity line (prototype .activity); done
  // actions of a turn are one «Сделано · Отменить» block; the cards of one batch are one card.
  const blocks: Block[] = []
  const batches = new Map<string, BatchBlock>()
  for (const e of v.entries) {
    const prev = blocks.at(-1)
    if (e.kind === 'approval' && e.batch) {
      const b = batches.get(e.batch.id)
      if (b) b.cards.push(e)
      else {
        const nb: BatchBlock = { cards: [e] }
        batches.set(e.batch.id, nb)
        blocks.push(nb)
      }
    } else if (e.kind === 'tool' && Array.isArray(prev) && prev[0].turnId === e.turnId) prev.push(e)
    else if (e.kind === 'done' && prev && 'done' in prev && prev.done[0].turnId === e.turnId) prev.done.push(e)
    else blocks.push(e.kind === 'tool' ? [e] : e.kind === 'done' ? { done: [e] } : e)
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
      <ProjectPicker
        chip
        current={project?.workspace ? { ...project, workspace: { id: project.workspace.id, name: project.workspace.name || chipName || '…' } } : project}
        outcomes={projectsOn} onPick={(p) => void pickProject(p).catch(fail)} />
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
              if ('done' in b) return <DoneLines key={b.done[0].key} items={b.done} />
              if ('cards' in b)
                return (
                  <BatchCard
                    key={b.cards[0].key}
                    items={b.cards}
                    onDecide={decide}
                    deciding={deciding}
                    autoFocus={active && b.cards.some((x) => x.callId === lastPending)}
                  />
                )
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
                  const speakable = !e.streaming && e.text.trim() !== ''
                  const footer =
                    ids.length > 0 || meta || e.stopped || e.partial || speakable ? (
                      <div className="msg-meta">
                        {speakable && <SpeakButton text={e.text} source={answerSource(v.threadId, e)} />}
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
          <SpeechBar owned={(src) => v.entries.some((x) => x.kind === 'assistant' && answerSource(v.threadId, x) === src)} />
          <Composer
            threadId={v.threadId}
            model={chosen || null}
            catalog={catalog}
            disabled={sending}
            onSend={send}
            onCommand={runCommand}
            onEscape={running ? () => void stop() : undefined}
            workspaceId={chipId}
            bar={(voice) => (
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
                <span className="push" />
                {voice}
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
            )}
          />
        </div>
      </div>
    </div>
  )
}

type BatchBlock = { cards: stream.ApprovalEntry[] }
type Block = stream.Entry | stream.ToolEntry[] | { done: stream.DoneEntry[] } | BatchBlock

/** Undo one action; the thread gets `action_undone`, errors (409) show as a toast. */
async function undoAction(id: string) {
  try {
    await invoke('undo_action', { id })
  } catch (e) {
    toast({ title: commandError(e), variant: 'danger' })
  }
}

/**
 * Actions a turn did without a card (change undoable-actions): one line each, «Отменить»
 * while the daemon keeps the inverse, «Отменить всё» for several.
 */
function DoneLines({ items }: { items: stream.DoneEntry[] }) {
  const [busy, setBusy] = useState(false)
  const open = items.filter((x) => stream.undoable(x))
  const run = async (ids: string[]) => {
    setBusy(true)
    for (const id of ids) await undoAction(id)
    setBusy(false)
  }
  return (
    <div className="done-lines msg" data-testid="done-lines">
      <ul className="m-0 flex list-none flex-col gap-1 p-0" aria-label={t.doneLabel}>
        {items.map((x) => (
          <li key={x.key} className="flex flex-wrap items-center gap-2 text-small" data-testid="done-line" data-undone={x.undone || undefined}>
            <span aria-hidden className={x.undone ? 'text-fg-3' : 'text-success-fg'}>
              {x.undone ? '↺' : '✓'}
            </span>
            <span className={cn(x.undone && 'text-fg-2 line-through')}>{x.summary}</span>
            {x.undone ? (
              <span className="text-fg-2">· {t.undone}</span>
            ) : (
              stream.undoable(x) && (
                <Button size="sm" variant="ghost" className="h-auto px-1" disabled={busy} aria-label={t.doneUndo(x.summary)} onClick={() => void run([x.undoId!])}>
                  {t.undo}
                </Button>
              )
            )}
          </li>
        ))}
      </ul>
      {open.length > 1 && (
        <Button size="sm" variant="ghost" className="mt-1 h-auto px-1" disabled={busy} onClick={() => void run(open.map((x) => x.undoId!))}>
          {t.undoAll}
        </Button>
      )}
    </div>
  )
}

/**
 * Calls of one model step that ask (change undoable-actions): one card «Разрешить все (n)»,
 * «Разрешать в этом проекте» when the thread has a project, or the usual cards one by one.
 */
function BatchCard({
  items,
  onDecide,
  deciding,
  autoFocus,
}: {
  items: stream.ApprovalEntry[]
  onDecide: (id: string, d: Decision) => Promise<void> | void
  deciding: ReadonlySet<string>
  autoFocus: boolean
}) {
  const [split, setSplit] = useState(false)
  const pending = items.filter((x) => x.status === 'pending')
  const all = pending.length === items.length && items.length > 1
  const ref = useRef<HTMLElement>(null)
  useEffect(() => {
    if (all && !split && autoFocus) ref.current?.focus()
  }, [all, split, autoFocus])
  if (!all || split)
    return (
      <>
        {items.map((e) => (
          <ApprovalCard key={e.key} approval={approval(e)} onDecide={onDecide} busy={deciding.has(e.callId)} autoFocus={autoFocus && e === pending[0]} />
        ))}
      </>
    )
  const busy = pending.some((x) => deciding.has(x.callId))
  const decideAll = (d: Decision) => {
    for (const x of pending) void onDecide(x.callId, d)
  }
  const project = items.find((x) => x.project)?.project ?? null
  const headId = `${items[0].callId}-batch`
  return (
    <section
      role="group"
      aria-labelledby={headId}
      ref={ref}
      tabIndex={-1}
      className="approval"
      data-testid="approval-batch"
      onKeyDown={(e) => {
        if (busy) return
        if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
          e.preventDefault()
          decideAll('allow')
        } else if (e.key === 'Escape') {
          e.preventDefault()
          e.stopPropagation()
          decideAll('deny')
        }
      }}
    >
      <header className="approval-head">
        <span id={headId}>✋ {t.batchHeading(items.length)}</span>
      </header>
      <div className="approval-body">
        <p className="mt-0 mb-2 text-small text-fg-2">{t.batchLead}</p>
        <ol className="m-0 flex flex-col gap-1 pl-5" data-testid="batch-items">
          {items.map((e) => {
            const a = approval(e)
            return (
              <li key={e.key}>
                <span className="font-medium">{a.title}</span>
                {a.quote && <span className="text-fg-2"> — «{a.quote}»</span>}
                {a.reason && <span className="block text-small text-fg-2">{a.reason}</span>}
              </li>
            )
          })}
        </ol>
        <div className="btn-row mt-3">
          <Button variant="primary" aria-keyshortcuts="Meta+Enter" disabled={busy} onClick={() => decideAll('allow')}>
            {t.batchAllowAll(items.length)} <Kbd aria-hidden className="border-on-accent/40 bg-transparent text-on-accent">⌘⏎</Kbd>
          </Button>
          {project ? (
            <Button disabled={busy} title={project} onClick={() => decideAll('allow-project')}>
              {t.approvalAllowProject}
            </Button>
          ) : (
            <Button disabled={busy} onClick={() => decideAll('allow-thread')}>
              {t.approvalAllowThread}
            </Button>
          )}
          <Button variant="ghost" disabled={busy} onClick={() => setSplit(true)}>
            {t.batchOneByOne}
          </Button>
          <Button variant="ghost" aria-keyshortcuts="Escape" disabled={busy} onClick={() => decideAll('deny')}>
            {t.batchDenyAll} <Kbd aria-hidden>Esc</Kbd>
          </Button>
        </div>
      </div>
    </section>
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
