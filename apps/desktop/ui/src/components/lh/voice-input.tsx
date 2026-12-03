import { Mic, Square, X } from 'lucide-react'
import { useEffect, useRef, useState, type RefObject } from 'react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { invoke } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { cn } from '@/lib/utils'
import {
  isPushToTalk,
  micExplained,
  recorder,
  setMicExplained,
  transcribe,
  vs,
  type Recording,
  type SttModelStatus,
} from '@/lib/voice'

type State =
  | { kind: 'idle' }
  | { kind: 'setup'; model: SttModelStatus }
  | { kind: 'starting' }
  | { kind: 'recording'; since: number }
  | { kind: 'transcribing' }

const MB = (b: number) => Math.round(b / 1_000_000)
const POLL_MS = 500

/**
 * Voice input for a text field (change add-voice-input): a microphone button, push-to-talk
 * (hold ⌥Space in the field), a level meter with «Отменить», and the setup dialog before the
 * first recording (download the model; explain the macOS microphone prompt before it shows).
 * The recognized text goes to `onText`; the user sends it.
 */
export function VoiceInput({
  field,
  onText,
  workspaceId,
  className,
}: {
  /** The field push-to-talk listens on. */
  field: RefObject<HTMLTextAreaElement | HTMLInputElement | null>
  onText(text: string): void
  /** The project the text is for (its privacy applies to recognition). */
  workspaceId?: string | null
  className?: string
}) {
  const [state, setState] = useState<State>({ kind: 'idle' })
  const [level, setLevel] = useState(0)
  const [error, setError] = useState<string | null>(null)
  const [now, setNow] = useState(0)
  const rec = useRef<Recording | null>(null)
  /** Push-to-talk released before the recording started. */
  const releasedEarly = useRef(false)
  const holding = useRef(false)

  async function record() {
    setError(null)
    setState({ kind: 'starting' })
    try {
      rec.current = await recorder().start((l) => setLevel(l))
      setState({ kind: 'recording', since: Date.now() })
      if (releasedEarly.current) {
        releasedEarly.current = false
        void latest.current.finish()
      }
    } catch (e) {
      const name = (e as { name?: string })?.name
      setError(
        name === 'NotAllowedError' || name === 'SecurityError'
          ? vs.denied
          : name === 'NotFoundError' || name === 'OverconstrainedError'
            ? vs.noDevice
            : `${vs.failed} ${commandError(e)}`,
      )
      setState({ kind: 'idle' })
    }
  }

  async function finish() {
    const r = rec.current
    if (!r) return
    rec.current = null
    setState({ kind: 'transcribing' })
    setLevel(0)
    try {
      const res = await transcribe(await r.stop(), workspaceId)
      if (res.text.trim()) onText(res.text.trim())
      else setError(vs.nothingHeard)
    } catch (e) {
      setError(commandError(e))
    } finally {
      setState({ kind: 'idle' })
    }
  }

  function cancel() {
    releasedEarly.current = false
    holding.current = false
    rec.current?.cancel()
    rec.current = null
    setLevel(0)
    setState({ kind: 'idle' })
    field.current?.focus()
  }

  /** Start: check the model and the explanation first; the dialog covers what is missing. */
  async function begin() {
    setError(null)
    let model: SttModelStatus
    try {
      model = await invoke('stt_model_status')
    } catch (e) {
      setError(commandError(e))
      return
    }
    if (model.state !== 'ready' || !micExplained()) {
      holding.current = false
      setState({ kind: 'setup', model })
      return
    }
    await record()
  }

  /** The handlers of this render, for listeners added once. */
  const latest = useRef({ begin, finish, cancel, kind: state.kind as State['kind'] })
  useEffect(() => {
    latest.current = { begin, finish, cancel, kind: state.kind }
  })

  const toggle = () => {
    if (state.kind === 'recording') void finish()
    else if (state.kind === 'idle') void begin()
  }

  // push-to-talk on the field
  useEffect(() => {
    const el = field.current
    if (!el) return
    const down = (e: Event) => {
      const k = e as KeyboardEvent
      const kind = latest.current.kind
      if (k.key === 'Escape' && (kind === 'recording' || kind === 'starting')) {
        k.preventDefault()
        k.stopPropagation()
        latest.current.cancel()
        return
      }
      if (!isPushToTalk(k)) return
      k.preventDefault() // no non-breaking space in the text
      if (k.repeat || holding.current || kind !== 'idle') return
      holding.current = true
      releasedEarly.current = false
      void latest.current.begin()
    }
    const up = (e: Event) => {
      const k = e as KeyboardEvent
      if (!holding.current || (k.code !== 'Space' && k.key !== 'Alt')) return
      holding.current = false
      const kind = latest.current.kind
      if (kind === 'recording') void latest.current.finish()
      else if (kind === 'starting') releasedEarly.current = true
    }
    el.addEventListener('keydown', down)
    el.addEventListener('keyup', up)
    return () => {
      el.removeEventListener('keydown', down)
      el.removeEventListener('keyup', up)
    }
  }, [field])

  // the timer while recording
  useEffect(() => {
    if (state.kind !== 'recording') return
    const t = setInterval(() => setNow(Date.now()), 500)
    return () => clearInterval(t)
  }, [state.kind])
  const elapsed = state.kind === 'recording' ? Math.max(0, Math.floor((now - state.since) / 1000)) : 0

  // drop a recording when the field goes away
  useEffect(() => () => rec.current?.cancel(), [])

  const recording = state.kind === 'recording' || state.kind === 'starting'
  const mmss = `${Math.floor(elapsed / 60)}:${String(elapsed % 60).padStart(2, '0')}`
  return (
    <div className={cn('voice-input', className)} data-state={state.kind}>
      {recording && (
        <div className="voice-panel" role="group" aria-label={vs.recording}>
          <span className="voice-dot" aria-hidden title={vs.recording} />
          <span
            className="voice-meter"
            role="meter"
            aria-label={vs.level}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={Math.round(level * 100)}
            data-testid="voice-level"
          >
            <span style={{ transform: `scaleX(${Math.max(0.02, level)})` }} />
          </span>
          <span className="voice-time" aria-hidden>
            {mmss}
          </span>
          <Button type="button" variant="ghost" size="sm" onClick={cancel}>
            <X className="size-3.5" aria-hidden />
            {vs.cancel}
          </Button>
        </div>
      )}
      {state.kind === 'transcribing' && (
        <span className="voice-status" role="status">
          {vs.transcribing}
        </span>
      )}
      {error && (
        <span className="voice-error" role="alert">
          {error}
        </span>
      )}
      <button
        type="button"
        className={cn('voice-mic', recording && 'is-recording')}
        aria-label={state.kind === 'recording' ? vs.stop : vs.mic}
        aria-pressed={recording}
        aria-keyshortcuts="Alt+Space"
        title={state.kind === 'recording' ? vs.stop : vs.micHint}
        disabled={state.kind === 'transcribing' || state.kind === 'starting'}
        onClick={toggle}
        data-testid="voice-mic"
      >
        {state.kind === 'recording' ? <Square className="size-3.5" aria-hidden /> : <Mic className="size-4" aria-hidden />}
      </button>
      {state.kind === 'setup' && (
        <VoiceSetup
          model={state.model}
          onClose={() => {
            setState({ kind: 'idle' })
            field.current?.focus()
          }}
          onReady={() => void record()}
        />
      )}
    </div>
  )
}

/**
 * Before the first recording: download the speech model (with progress) and explain the
 * macOS microphone prompt — like the first-run wizard, the system dialog never comes first.
 */
function VoiceSetup({ model: initial, onClose, onReady }: { model: SttModelStatus; onClose(): void; onReady(): void }) {
  const [model, setModel] = useState(initial)
  const [err, setErr] = useState<string | null>(null)
  const ready = model.state === 'ready'
  const explained = micExplained()

  useEffect(() => {
    if (model.state !== 'downloading') return
    const t = setInterval(() => {
      invoke('stt_model_status').then(setModel, (e) => setErr(commandError(e)))
    }, POLL_MS)
    return () => clearInterval(t)
  }, [model.state])

  const download = () => {
    setErr(null)
    invoke('stt_model_download', {}).then(setModel, (e) => setErr(commandError(e)))
  }
  const pct = model.total ? Math.floor((model.downloaded * 100) / model.total) : 0

  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="voice-setup" data-testid="voice-setup">
        <DialogHeader>
          <DialogTitle>{ready && !explained ? vs.micTitle : vs.setupTitle}</DialogTitle>
          <DialogDescription>{vs.setupLocal}</DialogDescription>
        </DialogHeader>
        {!ready ? (
          <div className="stack gap-2">
            <p className="m-0 text-body font-semibold">{vs.modelTitle}</p>
            <p className="m-0 text-body">{vs.modelText(MB(model.total))}</p>
            {model.state === 'downloading' && (
              <div className="stack gap-1">
                <div
                  className="voice-progress"
                  role="progressbar"
                  aria-label={vs.modelProgress}
                  aria-valuemin={0}
                  aria-valuemax={100}
                  aria-valuenow={pct}
                >
                  <span style={{ width: `${pct}%` }} />
                </div>
                <span className="text-small text-fg-2">
                  {pct}% · {MB(model.downloaded)} / {MB(model.total)} МБ
                </span>
              </div>
            )}
            {model.state === 'failed' && (
              <p className="m-0 text-small text-danger-fg" role="alert">
                {vs.modelFailed}: {model.error}
              </p>
            )}
          </div>
        ) : (
          <div className="stack gap-2">
            <p className="m-0 text-body">{explained ? vs.modelReady : vs.micText}</p>
            {!explained && <p className="m-0 text-small text-fg-2">{vs.micLater}</p>}
          </div>
        )}
        {err && (
          <p className="m-0 text-small text-danger-fg" role="alert">
            {err}
          </p>
        )}
        <DialogFooter>
          <Button type="button" variant="ghost" onClick={onClose}>
            {vs.notNow}
          </Button>
          {!ready ? (
            <Button type="button" variant="primary" onClick={download} disabled={model.state === 'downloading'}>
              {model.state === 'failed' ? vs.retry : vs.modelDownload(MB(model.total))}
            </Button>
          ) : (
            <Button
              type="button"
              variant="primary"
              autoFocus
              onClick={() => {
                setMicExplained()
                onClose()
                onReady()
              }}
            >
              {explained ? vs.record : vs.continue}
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
