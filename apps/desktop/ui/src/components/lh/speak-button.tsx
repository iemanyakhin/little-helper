import { Pause, Play, Square, Volume2 } from 'lucide-react'
import { Button } from '@/components/ui/button'
import type { SpeechStatus } from '@/lib/api'
import { active, control, speak, useSpeech } from '@/lib/speech'
import { t } from '@/strings'

// «Озвучить» under an assistant answer (change add-tts). While this answer is read the button
// turns into pause/resume, stop and a progress bar; another reading elsewhere leaves it a plain
// «Озвучить» (pressing it replaces that reading).

export function SpeechControls({ status, label }: { status: SpeechStatus; label: string }) {
  const paused = status.state === 'paused'
  const pct = Math.round(Math.min(1, Math.max(0, status.progress)) * 100)
  return (
    <span className="lh-speech" role="group" aria-label={label} data-testid="speech-controls">
      <Button
        size="sm"
        variant="ghost"
        aria-label={paused ? t.speechResume : t.speechPause}
        onClick={() => void control(paused ? 'resume' : 'pause')}
      >
        {paused ? <Play aria-hidden /> : <Pause aria-hidden />}
      </Button>
      <Button size="sm" variant="ghost" aria-label={t.speechStop} onClick={() => void control('stop')}>
        <Square aria-hidden />
      </Button>
      <span
        className="lh-speech-bar"
        role="progressbar"
        aria-label={t.speechProgress}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={pct}
        aria-valuetext={status.state === 'preparing' ? t.speechPreparing : t.speechParagraph(status.paragraph + 1, status.paragraphs)}
      >
        <span style={{ width: `${pct}%` }} />
      </span>
      <span className="text-fg-2" aria-hidden>
        {status.state === 'preparing' ? t.speechPreparing : paused ? t.speechPaused : t.speechParagraph(status.paragraph + 1, status.paragraphs)}
      </span>
    </span>
  )
}

export function SpeakButton({ text, source }: { text: string; source: string }) {
  const s = useSpeech()
  if (active(s) && s.source === source) return <SpeechControls status={s} label={t.speechReading} />
  return (
    <Button size="sm" variant="ghost" className="-ml-2" onClick={() => void speak(text, source)} data-testid="speak">
      <Volume2 aria-hidden />
      {t.speak}
    </Button>
  )
}

/** Above the composer: a reading that no answer on screen owns (`/say <text>`, the agent's
 *  `speak` tool, the Settings sample). */
export function SpeechBar({ owned }: { owned: (source: string) => boolean }) {
  const s = useSpeech()
  if (!active(s) || (s.source && owned(s.source))) return null
  return (
    <div className="lh-speech-row" data-testid="speech-bar">
      <Volume2 aria-hidden className="size-4 text-fg-2" />
      <span>{t.speechReading}</span>
      <SpeechControls status={s} label={t.speechReading} />
    </div>
  )
}
