import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react'
import { useData } from '@/app/data'
import { navigate } from '@/app/route'
import { Extended } from '@/app/mode'
import { ApprovalCard } from '@/components/lh/approval-card'
import { Icon } from '@/components/lh/icons'
import { MessageBubble } from '@/components/lh/message-bubble'
import { ToolCallLine } from '@/components/lh/tool-call-line'
import { Button } from '@/components/ui/button'
import { Kbd } from '@/components/ui/kbd'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { follow, invoke, unfollow, type StreamItem } from '@/lib/api'
import { useBox } from '@/lib/box'
import { errorText, modelOptions, shortTime } from '@/lib/chat/format'
import { startThread } from '@/lib/chat/quickask'
import * as stream from '@/lib/chat/stream'
import { approval, toolCall, wireDecision } from '@/lib/chat/view-models'
import type { Decision } from '@/lib/types'
import { cn } from '@/lib/utils'
import { t } from '@/strings'
import { UsedFacts } from './used-facts'

/** Extraction runs after a turn finishes; look at the review queue again a moment later. */
const BADGE_AFTER_TURN_MS = [500, 4_000]

interface Props {
  /** The chat page is shown (it stays mounted, following its thread, while hidden). */
  active: boolean
  threadId?: string
  /** Scroll to and highlight this event (a fact's source link). */
  focusSeq?: number
}

/**
 * Main window chat (desktop-app "Main window chat", "Approval cards"; memory-ui "Memory usage
 * in chat"): the transcript of one thread as it streams, tool-call lines, approval cards,
 * Stop, the model picker. Same behaviour as the legacy `main.js`.
 */
export function ChatPage({ active, threadId, focusSeq }: Props) {
  const data = useData()
  const { fail, setBanner, refreshThreads, refreshPending } = data
  const [v, view, version] = useBox(() => stream.initial(null))
  const [text, setText] = useState('')
  const [model, setModel] = useState('')
  const [sending, setSending] = useState(false)
  const [deciding, setDeciding] = useState<ReadonlySet<string>>(new Set())
  /** The event a source link asked for (the thread it belongs to, and its seq). */
  const [focus, setFocus] = useState<{ threadId: string; seq: number } | null>(null)
  const scrolledTo = useRef<number | null>(null)
  const box = useRef<HTMLDivElement>(null)
  const input = useRef<HTMLTextAreaElement>(null)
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
      input.current?.focus()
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

  const send = async () => {
    const body = text.trim()
    if (!body || sending) return
    const m = model || null
    setSending(true)
    try {
      if (v.threadId) {
        await invoke('send_message', { threadId: v.threadId, text: body, model: m })
      } else {
        // create → follow → send: the first answer streams from its first delta
        const sent = await startThread(body, m, invoke, async (id) => {
          await unfollow()
          view.set(stream.initial(id))
          await follow(id, 0, onItemFor(id))
        })
        navigate({ page: 'chat', threadId: sent.thread.id })
      }
      setText('')
      setBanner(null)
      atBottom.current = true
      await refreshThreads()
    } catch (e) {
      fail(e)
    } finally {
      setSending(false)
    }
  }

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === 'Escape' && stream.running(view.get())) {
      e.preventDefault()
      void stop()
      return
    }
    if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
      e.preventDefault()
      void send()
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
  const defaultLabel = data.settings.default_model ? `${t.defaultModel} (${data.settings.default_model})` : t.defaultModel
  const thread = data.threads?.find((th) => th.id === v.threadId)
  const title = thread?.title
  const chosen = model || data.settings.default_model || ''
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

  return (
    <div className={cn('lh-chat', !active && 'hidden')} data-testid="chat">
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
          <div className="mb-5 flex items-start justify-between gap-3">
            <div className="min-w-0">
              <h1 className="t-section truncate">{title || t.emptyChatTitle}</h1>
              {thread ? (
                <span className="text-small text-fg-2">{t.threadStarted(shortTime(thread.created_at))}</span>
              ) : (
                <span className="text-small text-fg-2">{t.emptyChatText}</span>
              )}
            </div>
            <div className="flex shrink-0 items-center gap-1">
              <Extended>
                {totalTokens > 0 && <span className="mr-2 text-small text-fg-2 tabular">{t.threadTokens(totalTokens)}</span>}
              </Extended>
              <ThreadsMenu current={v.threadId} />
            </div>
          </div>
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
                  <p key={e.key} className="msg text-body text-danger-fg" data-testid="turn-error">
                    {t.errorTitle}: {errorText(e.errorClass, e.message)}
                  </p>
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
        <form
          className="composer"
          onSubmit={(e) => {
            e.preventDefault()
            void send()
          }}
        >
          <textarea
            ref={input}
            aria-label={t.composerLabel}
            placeholder={t.composerPlaceholder}
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={onKeyDown}
            rows={2}
            autoFocus
          />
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
        </form>
      </div>
    </div>
  )
}

/** Several tool calls of one turn: one collapsed line «Искал в памяти · Прочитал файл — 2 шага, 0,2 с». */
function ActivityGroup({ tools }: { tools: stream.ToolEntry[] }) {
  const [open, setOpen] = useState(false)
  const id = useId()
  const busy = tools.find((x) => x.status === 'running' || x.status === 'awaiting_approval')
  const labels = [...new Set(tools.map((x) => t.toolDoing[x.tool] ?? x.tool))]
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

/** The threads of the chat (prototype: the chat screen owns its conversations). */
function ThreadsMenu({ current }: { current: string | null }) {
  const { threads } = useData()
  const [open, setOpen] = useState(false)
  return (
    <>
      <Popover open={open} onOpenChange={setOpen}>
        <PopoverTrigger asChild>
          <Button variant="ghost" size="sm" aria-label={t.threadsMenu}>
            {t.threadsMenu}
            <Icon name="chevronDown" size={12} />
          </Button>
        </PopoverTrigger>
        <PopoverContent align="end" className="w-80 p-1">
          {!threads?.length ? (
            <p className="m-0 px-2 py-1.5 text-small text-fg-2">{t.noThreads}</p>
          ) : (
            <ul className="m-0 flex max-h-80 list-none flex-col gap-px overflow-auto p-0" aria-label={t.navThreads}>
              {threads.map((th) => (
                <li key={th.id}>
                  <a
                    href={`#/chat/${encodeURIComponent(th.id)}`}
                    aria-current={th.id === current ? 'page' : undefined}
                    className="nav-item h-auto py-1"
                    onClick={() => setOpen(false)}
                  >
                    <span className="label">{th.title || t.untitled}</span>
                    {th.status === 'waiting_approval' && <span className="count attn">!</span>}
                    <span className="count">{shortTime(th.updated_at)}</span>
                  </a>
                </li>
              ))}
            </ul>
          )}
        </PopoverContent>
      </Popover>
      <Button
        variant="ghost"
        size="icon"
        aria-label={`${t.newThread} (⌘N)`}
        title={`${t.newThread} (⌘N)`}
        onClick={() => navigate({ page: 'chat' })}
      >
        <Icon name="plus" />
      </Button>
    </>
  )
}
