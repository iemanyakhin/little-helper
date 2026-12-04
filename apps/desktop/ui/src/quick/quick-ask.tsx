import { useCallback, useEffect, useRef, useState, type KeyboardEvent } from 'react'
import { Icon } from '@/components/lh/icons'
import { VoiceInput } from '@/components/lh/voice-input'
import { Button } from '@/components/ui/button'
import { Kbd } from '@/components/ui/kbd'
import { follow, invoke, unfollow, type StreamItem } from '@/lib/api'
import { useBox } from '@/lib/box'
import { commandError, errorText } from '@/lib/chat/format'
import { quickSend } from '@/lib/chat/quickask'
import * as stream from '@/lib/chat/stream'
import { t } from '@/strings'
import { toolName } from '@/lib/tools'

/**
 * Quick ask window (desktop-app "Quick ask window", "First-run default model"): one input;
 * Enter sends a new thread with the default model and streams the answer here; Esc hides the
 * window; a link opens the thread in the main window. Without a default model nothing is
 * sent and the window offers the model choice in the main window.
 */
export function QuickAsk() {
  const [v, view] = useBox(() => stream.initial(null))
  const [text, setText] = useState('')
  const [busy, setBusy] = useState(false)
  const [needsModel, setNeedsModel] = useState(false)
  const [failure, setFailure] = useState<string | null>(null)
  const input = useRef<HTMLInputElement>(null)

  useEffect(() => {
    const onFocus = () => input.current?.focus()
    window.addEventListener('focus', onFocus)
    return () => window.removeEventListener('focus', onFocus)
  }, [])
  useEffect(() => {
    if (!busy) input.current?.focus()
  }, [busy])

  const onItemFor = useCallback(
    (id: string) => (item: StreamItem) => {
      if (view.get().threadId !== id) return
      stream.apply(view.get(), item)
      view.changedSoon()
    },
    [view],
  )

  const onKeyDown = async (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Escape') {
      e.preventDefault()
      await invoke('hide_quick').catch(() => {})
      return
    }
    if (e.key !== 'Enter' || e.nativeEvent.isComposing || !text.trim() || busy) return
    e.preventDefault()
    await send(text)
  }

  const send = async (body: string) => {
    if (!body.trim() || busy) return
    setBusy(true)
    setFailure(null)
    try {
      // create → follow → send: the answer streams from its first delta
      const r = await quickSend(body.trim(), invoke, async (threadId) => {
        await unfollow()
        view.set(stream.initial(threadId))
        await follow(threadId, 0, onItemFor(threadId))
      })
      setNeedsModel(!!r.needsModel)
      if (!r.needsModel) setText('')
    } catch (err) {
      setFailure(commandError(err))
    } finally {
      setBusy(false)
    }
  }

  const answer = stream.lastAnswer(v)
  const err = v.entries.findLast((e) => e.kind === 'error')
  const approvals = stream.pendingApprovals(v)
  const status = needsModel
    ? t.chooseModelTitle
    : failure
      ? failure
      : err
        ? errorText(err.errorClass, err.message)
        : approvals.length
          ? t.quickApproval(toolName(approvals[0].tool))
          : v.connection === 'reconnecting'
            ? t.reconnecting
            : stream.running(v)
              ? '…'
              : ''

  return (
    <main
      className="flex h-screen flex-col overflow-hidden rounded-lg border border-line bg-raised text-fg"
      aria-label={t.quickLabel}
    >
      <div className="flex h-14 shrink-0 items-center gap-3 border-b border-line px-5">
        <Icon name="quick" size={18} className="shrink-0 text-fg-2" />
        <input
          ref={input}
          aria-label={t.quickLabel}
          placeholder={t.quickPlaceholder}
          className="min-w-0 flex-1 bg-transparent text-[18px] placeholder:text-fg-3 focus-visible:outline-none"
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={onKeyDown}
          disabled={busy}
          autoComplete="off"
          autoFocus
        />
        {/* dictation: tap or ⌥Space, stops after a pause (change simplify-voice-ux) */}
        <VoiceInput
          field={input}
          className="drop-down"
          onText={(said) => setText((v) => (v.trim() ? `${v.trimEnd()} ${said}` : said))}
          onSend={(said) => {
            const body = text.trim() ? `${text.trimEnd()} ${said}` : said
            setText(body)
            void send(body)
          }}
        />
      </div>
      <div className="min-h-0 flex-1 overflow-auto px-5 py-3 text-body-lg whitespace-pre-wrap" data-testid="quick-answer">
        {answer}
      </div>
      <footer className="flex items-center gap-4 border-t border-line bg-app px-3 py-1 text-small text-fg-2">
        <span role="status" className="min-w-0 truncate" data-testid="quick-status">
          {status}
        </span>
        <span className="flex-1" />
        {needsModel && (
          <Button
            size="sm"
            variant="primary"
            onClick={() => {
              setNeedsModel(false)
              void invoke('choose_model')
            }}
          >
            {t.chooseModelButton}
          </Button>
        )}
        {v.threadId && (
          <Button
            size="sm"
            variant="link"
            onClick={() => v.threadId && void invoke('open_in_main', { threadId: v.threadId })}
          >
            {t.openInMain}
          </Button>
        )}
        <span className="flex items-center gap-1">
          <Kbd>↩</Kbd> {t.quickSend}
        </span>
        <span className="flex items-center gap-1">
          <Kbd>Esc</Kbd> {t.quickHide}
        </span>
      </footer>
    </main>
  )
}
