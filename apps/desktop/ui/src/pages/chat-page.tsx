import { ArrowUp, Square } from 'lucide-react'
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react'
import { useData } from '@/app/data'
import { navigate } from '@/app/route'
import { ApprovalCard } from '@/components/lh/approval-card'
import { MessageBubble } from '@/components/lh/message-bubble'
import { ToolCallLine } from '@/components/lh/tool-call-line'
import { Button } from '@/components/ui/button'
import { Kbd } from '@/components/ui/kbd'
import { NativeSelect } from '@/components/ui/native-select'
import { Textarea } from '@/components/ui/textarea'
import { follow, invoke, unfollow, type StreamItem } from '@/lib/api'
import { useBox } from '@/lib/box'
import { errorText, modelOptions } from '@/lib/chat/format'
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
  const title = data.threads?.find((th) => th.id === v.threadId)?.title

  return (
    <div className={cn('flex h-full flex-col', !active && 'hidden')} data-testid="chat">
      {data.banner && (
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
      )}
      <div
        ref={box}
        onScroll={onScroll}
        className="min-h-0 flex-1 overflow-auto"
        role="log"
        aria-label={title || t.emptyChatTitle}
        aria-live="off"
      >
        <div className="mx-auto flex max-w-(--lh-size-content-max) flex-col gap-4 px-8 pt-6 pb-8">
          {v.entries.length === 0 && (
            <div className="pt-10 text-center">
              <h1 className="m-0 text-title font-semibold">{t.emptyChatTitle}</h1>
              <p className="mt-1 text-fg-2">{t.emptyChatText}</p>
            </div>
          )}
          {v.entries.map((e) => {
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
                return (
                  <div
                    key={e.key}
                    {...seqProps}
                    className={cn('flex flex-col gap-1', hl && 'rounded-md ring-2 ring-attention-border')}
                  >
                    <MessageBubble role="assistant" streaming={e.streaming}>
                      {e.text}
                    </MessageBubble>
                    {(e.stopped || e.partial) && (
                      <span className="text-small text-fg-2">{e.stopped ? t.stopped : t.partial}</span>
                    )}
                    {ids.length > 0 && (
                      <UsedFacts ids={ids} onOpen={(factId) => navigate({ page: 'memory', factId })} />
                    )}
                  </div>
                )
              }
              case 'tool':
                return <ToolCallLine key={e.key} tool={toolCall(e)} />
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
                  <p key={e.key} className="m-0 text-danger-fg" data-testid="turn-error">
                    {t.errorTitle}: {errorText(e.errorClass, e.message)}
                  </p>
                )
              case 'stopped':
                return (
                  <p key={e.key} className="m-0 text-small text-fg-2" data-testid="turn-stopped">
                    {t.stopped}
                  </p>
                )
            }
          })}
        </div>
      </div>
      <form
        className="mx-auto w-full max-w-(--lh-size-content-max) px-8 pb-5"
        onSubmit={(e) => {
          e.preventDefault()
          void send()
        }}
      >
        <div className="flex flex-col gap-2 rounded-md border border-control bg-surface p-2 focus-within:border-ring">
          <Textarea
            ref={input}
            aria-label={t.composerLabel}
            placeholder={t.composerPlaceholder}
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={onKeyDown}
            rows={2}
            autoFocus
            className="min-h-12 border-0 bg-transparent focus-visible:border-0"
          />
          <div className="flex items-center gap-2">
            <NativeSelect
              aria-label={t.model}
              value={model}
              onChange={(e) => setModel(e.target.value)}
              className="max-w-72 text-small"
            >
              <option value="">{defaultLabel}</option>
              {modelOptions(data.models).map((o) => (
                <option key={o.value} value={o.value}>
                  {o.label}
                </option>
              ))}
            </NativeSelect>
            <span className="flex-1" />
            {running && (
              <Button type="button" onClick={stop}>
                <Square aria-hidden className="size-3" />
                {t.stop}
              </Button>
            )}
            <Button type="submit" variant="primary" disabled={sending} aria-keyshortcuts="Enter">
              <ArrowUp aria-hidden />
              {t.send}
              <Kbd aria-hidden className="border-on-accent/40 bg-transparent text-on-accent">
                ↩
              </Kbd>
            </Button>
          </div>
        </div>
      </form>
    </div>
  )
}
