import { Mic, Square, X } from 'lucide-react'
import { useEffect, useRef, useState, type RefObject } from 'react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { invoke } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { cn } from '@/lib/utils'
import { Endpointer } from '@/lib/vad'
import {
  autoSendEnabled,
  isPushToTalk,
  needsExplanation,
  recorder,
  setMicExplained,
  transcribe,
  vs,
  type Recording,
  type SttModelStatus,
} from '@/lib/voice'

type State =
  | { kind: 'idle' }
  /** The model is missing: the inline offer (and its download progress). */
  | { kind: 'offer'; model: SttModelStatus }
  /** Before the very first macOS prompt. */
  | { kind: 'explain' }
  | { kind: 'starting' }
  | { kind: 'recording'; since: number }
  | { kind: 'transcribing' }

/** How the recording ends: `tap` — hands-free, stops on silence or a second tap; `hold` — on release. */
type Mode = 'tap' | 'hold'

const MB = (b: number) => Math.round(b / 1_000_000)
const POLL_MS = 500
/** ⌥Space held longer than this is push-to-talk (release ends it); shorter is a tap. */
export const HOLD_MS = 400

/** A voice input on screen that ⌥Space can drive. */
interface Target {
  field?: RefObject<HTMLTextAreaElement | HTMLInputElement | null>
  /** The page's main field (composer, «Записать мысль…»): ⌥Space goes here when no field has focus. */
  primary: boolean
  /** The app-wide fallback (no field): a thought for the Inbox. */
  global: boolean
  kind(): State['kind']
  press(): void
  release(): void
  cancel(): void
}

const targets = new Set<Target>()
let pressedAt = 0
let pressedTarget: Target | null = null

/** Which voice input ⌥Space drives: the busy one, the focused field's, the page's main one, else the app-wide one. */
export function pickTarget(active: Element | null = document.activeElement): Target | undefined {
  const all = [...targets]
  // pages stay mounted while hidden (the chat): their fields do not count
  const shown = (t: Target) => Boolean(t.field?.current && !t.field.current.closest('.hidden, [hidden]'))
  return (
    all.find((t) => t.kind() !== 'idle') ??
    all.find((t) => shown(t) && t.field?.current === active) ??
    all.filter((t) => t.primary && !t.global && shown(t)).at(-1) ??
    all.find((t) => t.global)
  )
}

function onKeyDown(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    const busy = [...targets].find((t) => ['starting', 'recording', 'offer'].includes(t.kind()))
    if (busy) {
      e.preventDefault()
      e.stopPropagation()
      busy.cancel()
    }
    return
  }
  if (!isPushToTalk(e)) return
  e.preventDefault() // no non-breaking space in the text
  if (e.repeat || pressedTarget) return
  const t = pickTarget()
  if (!t) return
  pressedAt = Date.now()
  pressedTarget = t
  t.press()
}

function onKeyUp(e: KeyboardEvent) {
  if (!pressedTarget || (e.code !== 'Space' && e.key !== 'Alt')) return
  const t = pressedTarget
  pressedTarget = null
  if (Date.now() - pressedAt >= HOLD_MS) t.release()
}

function register(t: Target): () => void {
  if (targets.size === 0) {
    window.addEventListener('keydown', onKeyDown, true)
    window.addEventListener('keyup', onKeyUp, true)
  }
  targets.add(t)
  return () => {
    targets.delete(t)
    if (pressedTarget === t) pressedTarget = null
    if (targets.size === 0) {
      window.removeEventListener('keydown', onKeyDown, true)
      window.removeEventListener('keyup', onKeyUp, true)
    }
  }
}

/**
 * Voice input for a text field (changes add-voice-input, simplify-voice-ux). One action:
 * tap the microphone (or ⌥Space anywhere in the window) and speak — the recording stops by
 * itself after a pause (VAD) or on a second tap; holding ⌥Space records until release. The
 * first time the model download is offered inline and, only before the very first macOS
 * prompt, the explanation shows. The text goes to `onText`; with «Отправлять сразу» on and an
 * `onSend`, it is sent at once.
 */
export function VoiceInput({
  field,
  onText,
  onSend,
  workspaceId,
  primary = true,
  global = false,
  className,
}: {
  /** The field the text is for (⌥Space drives this input while it has focus). */
  field?: RefObject<HTMLTextAreaElement | HTMLInputElement | null>
  onText(text: string): void
  /** Send the dictated text right away (used when «Отправлять сразу» is on). */
  onSend?(text: string): void
  /** The project the text is for (its privacy applies to recognition). */
  workspaceId?: string | null
  /** ⌥Space comes here when no voice field has focus. */
  primary?: boolean
  /** The app-wide fallback: no microphone button, a floating panel while busy. */
  global?: boolean
  className?: string
}) {
  const [state, setState] = useState<State>({ kind: 'idle' })
  const [level, setLevel] = useState(0)
  const [error, setError] = useState<string | null>(null)
  const [now, setNow] = useState(0)
  const rec = useRef<Recording | null>(null)
  const mode = useRef<Mode>('tap')
  /** Push-to-talk released before the recording started. */
  const releasedEarly = useRef(false)

  async function record() {
    setError(null)
    setState({ kind: 'starting' })
    const vad = new Endpointer()
    let last = Date.now()
    let ended = false
    try {
      rec.current = await recorder().start((l) => {
        setLevel(l)
        const t = Date.now()
        // levels are RMS × 4 (levelOf); the endpointer takes the RMS
        const r = vad.push(l / 4, Math.max(1, t - last))
        last = t
        if (r !== 'continue' && !ended && (mode.current === 'tap' || r === 'max_length')) {
          ended = true
          void latest.current.finish()
        }
      })
      setMicExplained() // the system prompt was answered with «Allow»: never explain again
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
      const said = res.text.trim()
      if (!said) setError(vs.nothingHeard)
      else if (onSend && (await autoSendEnabled())) onSend(said)
      else onText(said)
    } catch (e) {
      setError(commandError(e))
    } finally {
      setState({ kind: 'idle' })
    }
  }

  function cancel() {
    releasedEarly.current = false
    rec.current?.cancel()
    rec.current = null
    setLevel(0)
    setState({ kind: 'idle' })
    field?.current?.focus()
  }

  /** Model ready? Explanation needed? Then record. */
  async function begin(how: Mode) {
    mode.current = how
    releasedEarly.current = false
    setError(null)
    let model: SttModelStatus
    try {
      model = await invoke('stt_model_status')
    } catch (e) {
      setError(commandError(e))
      return
    }
    if (model.state !== 'ready') {
      setState({ kind: 'offer', model })
      return
    }
    await afterModel()
  }

  async function afterModel() {
    if (await needsExplanation()) {
      setState({ kind: 'explain' })
      return
    }
    await record()
  }

  /** The handlers of this render, for listeners added once. */
  const latest = useRef({ begin, finish, cancel, afterModel, kind: state.kind as State['kind'] })
  useEffect(() => {
    latest.current = { begin, finish, cancel, afterModel, kind: state.kind }
  })

  const toggle = () => {
    if (state.kind === 'recording') void finish()
    else if (state.kind === 'idle') void begin('tap')
  }

  // ⌥Space: a tap starts a hands-free recording (a second tap ends it), holding records until release
  useEffect(
    () =>
      register({
        field,
        primary,
        global,
        kind: () => latest.current.kind,
        press: () => {
          const k = latest.current.kind
          if (k === 'recording') void latest.current.finish()
          else if (k === 'idle') void latest.current.begin('hold')
        },
        release: () => {
          const k = latest.current.kind
          if (mode.current !== 'hold') return
          if (k === 'recording') void latest.current.finish()
          else if (k === 'starting') releasedEarly.current = true
        },
        cancel: () => latest.current.cancel(),
      }),
    [field, primary, global],
  )
  // a short press turns push-to-talk into a hands-free recording
  useEffect(() => {
    const up = (e: KeyboardEvent) => {
      if ((e.code === 'Space' || e.key === 'Alt') && mode.current === 'hold' && Date.now() - pressedAt < HOLD_MS) {
        mode.current = 'tap'
      }
    }
    window.addEventListener('keyup', up)
    return () => window.removeEventListener('keyup', up)
  }, [])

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
  if (global && state.kind === 'idle' && !error) return null
  return (
    <div className={cn('voice-input', global && 'voice-global', className)} data-state={state.kind}>
      {global && <span className="voice-global-title">{vs.globalTitle}</span>}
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
      {state.kind === 'offer' && (
        <ModelOffer
          model={state.model}
          onClose={() => {
            setState({ kind: 'idle' })
            field?.current?.focus()
          }}
          onReady={() => void latest.current.afterModel()}
        />
      )}
      {error && (
        <span className="voice-error" role="alert">
          {error}
          {global && (
            <Button type="button" variant="ghost" size="sm" onClick={() => setError(null)}>
              {vs.close}
            </Button>
          )}
        </span>
      )}
      {!global && (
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
      )}
      {state.kind === 'explain' && (
        <MicExplanation
          onClose={() => {
            setState({ kind: 'idle' })
            field?.current?.focus()
          }}
          onContinue={() => void record()}
        />
      )}
    </div>
  )
}

/**
 * The model is missing: offered right where the user tapped (no dialog). One click downloads
 * it with progress; when it is ready the recording starts by itself.
 */
function ModelOffer({ model: initial, onClose, onReady }: { model: SttModelStatus; onClose(): void; onReady(): void }) {
  const [model, setModel] = useState(initial)
  const [err, setErr] = useState<string | null>(null)
  const started = useRef(false)

  useEffect(() => {
    if (model.state !== 'downloading') return
    const t = setInterval(() => {
      invoke('stt_model_status').then(setModel, (e) => setErr(commandError(e)))
    }, POLL_MS)
    return () => clearInterval(t)
  }, [model.state])
  useEffect(() => {
    if (model.state === 'ready' && !started.current) {
      started.current = true
      onReady()
    }
  }, [model.state, onReady])

  const download = () => {
    setErr(null)
    invoke('stt_model_download', {}).then(setModel, (e) => setErr(commandError(e)))
  }
  const pct = model.total ? Math.floor((model.downloaded * 100) / model.total) : 0
  return (
    <div className="voice-offer" role="group" aria-label={vs.modelTitle} data-testid="voice-offer">
      <p className="m-0 text-small">
        <b className="font-medium">{vs.modelTitle}.</b> {vs.modelText(MB(model.total))}
      </p>
      {model.state === 'downloading' ? (
        <div className="flex items-center gap-2">
          <div
            className="voice-progress flex-1"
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
      ) : (
        <div className="flex items-center gap-2">
          <Button type="button" size="sm" variant="primary" onClick={download} autoFocus>
            {model.state === 'failed' ? vs.retry : vs.modelDownload(MB(model.total))}
          </Button>
          <Button type="button" size="sm" variant="ghost" onClick={onClose}>
            {vs.notNow}
          </Button>
        </div>
      )}
      {model.state === 'failed' && (
        <p className="m-0 text-small text-danger-fg" role="alert">
          {vs.modelFailed}: {model.error}
        </p>
      )}
      {err && (
        <p className="m-0 text-small text-danger-fg" role="alert">
          {err}
        </p>
      )}
    </div>
  )
}

/** Only before the very first macOS microphone prompt: what will appear and why. */
function MicExplanation({ onClose, onContinue }: { onClose(): void; onContinue(): void }) {
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="voice-setup" data-testid="voice-setup">
        <DialogHeader>
          <DialogTitle>{vs.micTitle}</DialogTitle>
          <DialogDescription>{vs.setupLocal}</DialogDescription>
        </DialogHeader>
        <div className="stack gap-2">
          <p className="m-0 text-body">{vs.micText}</p>
          <p className="m-0 text-small text-fg-2">{vs.micLater}</p>
        </div>
        <DialogFooter>
          <Button type="button" variant="ghost" onClick={onClose}>
            {vs.notNow}
          </Button>
          <Button
            type="button"
            variant="primary"
            autoFocus
            onClick={() => {
              setMicExplained()
              onClose()
              onContinue()
            }}
          >
            {vs.continue}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
