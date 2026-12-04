import { useEffect, useState, type ReactNode } from 'react'
import { useData } from '@/app/data'
import { navigate } from '@/app/route'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { Switch } from '@/components/ui/switch'
import { toast } from '@/components/ui/toast'
import { invoke, type VoiceList } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import {
  ACTION_REMINDERS,
  CHANNELS,
  DAYS,
  FREQUENCIES,
  momentText,
  nudgesOf,
  productivityOf,
  TONE_EXAMPLE,
  TONES,
  type BackupStatus,
} from '@/lib/reminders'
import { reviewOn } from '@/lib/review'
import { speak } from '@/lib/speech'
import { t } from '@/strings'
import { RemindersSection } from './reminders'

// Settings sections beyond the basics (prototype settings.html): language, the brief and review
// schedule, goals and reminders (`nudges.*`), Telegram, memory backup and MCP. Every write is
// `set_setting` with one key the app may change; the daemon validates the value and the
// screen shows what it answered.

export function Row({ title, hint, children }: { title: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <div className="setting">
      <div className="txt">
        <b>{title}</b>
        {hint && <span className="hint">{hint}</span>}
      </div>
      <div className="ctl">{children}</div>
    </div>
  )
}

export function ErrorLine({ text }: { text: string }) {
  return (
    <p role="alert" className="m-0 py-1 text-small text-danger-fg">
      {text}
    </p>
  )
}

/** Write one setting; the error of the last failed write is kept for the section. */
function useSetting() {
  const { setSettings } = useData()
  const [error, setError] = useState<string | null>(null)
  const set = async (key: string, value: unknown) => {
    try {
      setError(null)
      setSettings(await invoke('set_setting', { key, value }))
      return true
    } catch (e) {
      setError(commandError(e))
      return false
    }
  }
  return { set, error }
}

function Seg({ label, options, value, onChange }: { label: string; options: [string, string][]; value: string; onChange: (v: string) => void }) {
  return (
    <div className="seg" role="group" aria-label={label}>
      {options.map(([v, l]) => (
        <button key={v} type="button" aria-pressed={value === v} onClick={() => onChange(v)}>
          {l}
        </button>
      ))}
    </div>
  )
}

/** A time field (`HH:MM`). */
type TimeProps = { label: string; value: string; onCommit: (v: string) => void }
// keyed by the saved value: a change from the daemon resets the field
const TimeField = (p: TimeProps) => <TimeInput key={p.value} {...p} />
function TimeInput({ label, value, onCommit }: TimeProps) {
  const [v, setV] = useState(value)
  // written on blur or Enter: a time field passes through partial values while typing
  const commit = () => {
    if (/^\d{2}:\d{2}$/.test(v) && v !== value) onCommit(v)
  }
  return (
    <Input
      type="time"
      className="w-28"
      aria-label={label}
      value={v}
      onChange={(e) => setV(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => e.key === 'Enter' && commit()}
    />
  )
}

type NumberProps = { label: string; value: number; min: number; max: number; onCommit: (n: number) => void }
const NumberField = (p: NumberProps) => <NumberInput key={p.value} {...p} />
function NumberInput({ label, value, min, max, onCommit }: NumberProps) {
  const [v, setV] = useState(String(value))
  const commit = () => {
    const n = Number(v)
    if (Number.isInteger(n) && n >= min && n <= max && n !== value) onCommit(n)
    else setV(String(value))
  }
  return (
    <Input
      type="number"
      inputMode="numeric"
      min={min}
      max={max}
      className="w-20"
      aria-label={label}
      value={v}
      onChange={(e) => setV(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => e.key === 'Enter' && commit()}
    />
  )
}

/** General: `ui.language` (the daemon's texts: agent, bot, CLI). */
export function LanguageRow() {
  const { settings } = useData()
  const { set, error } = useSetting()
  const lang = ((settings.values?.ui as { language?: string } | undefined)?.language ?? 'ru') as string
  return (
    <>
      <Row title={t.setLanguage} hint={t.setLanguageHint}>
        <NativeSelect aria-label={t.setLanguage} value={lang} onChange={(e) => void set('ui.language', e.target.value)}>
          <option value="ru">{t.setLangRu}</option>
          <option value="en">{t.setLangEn}</option>
        </NativeSelect>
      </Row>
      {error && <ErrorLine text={error} />}
    </>
  )
}

/** Modules: the morning brief time and the weekly review day and time (review 4.3). */
export function ScheduleRows() {
  const { settings } = useData()
  const { set, error } = useSetting()
  const p = productivityOf(settings)
  return (
    <div data-testid="schedule">
      <Row title={t.setBrief} hint={t.setBriefHint}>
        <TimeField label={t.setBriefTime} value={p.brief_time ?? ''} onCommit={(v) => void set('modules.productivity.brief_time', v)} />
        {p.brief_time && (
          <Button size="sm" variant="ghost" onClick={() => void set('modules.productivity.brief_time', null)}>
            {t.setBriefReset}
          </Button>
        )}
      </Row>
      {reviewOn(settings) && (
        <Row title={t.setReview} hint={t.setReviewHint}>
          <NativeSelect aria-label={t.setReviewDay} value={p.review_day} onChange={(e) => void set('modules.productivity.review_day', e.target.value)}>
            {DAYS.map(([v, l]) => (
              <option key={v} value={v}>
                {l}
              </option>
            ))}
          </NativeSelect>
          <TimeField label={t.setReviewTime} value={p.review_time} onCommit={(v) => void set('modules.productivity.review_time', v)} />
        </Row>
      )}
      {error && <ErrorLine text={error} />}
    </div>
  )
}

/** «Цели и напоминания»: the `nudges.*` fields (add-reminders 5.4) and the reminder list. */
export function NudgesSection() {
  const { settings } = useData()
  const { set, error } = useSetting()
  const n = nudgesOf(settings)
  const toggle = (list: string[], v: string, on: boolean) => (on ? [...list.filter((x) => x !== v), v] : list.filter((x) => x !== v))
  return (
    <section aria-label={t.setReminders}>
      <Row title={t.setTone} hint={t.setToneHint}>
        <Seg label={t.setTone} options={TONES} value={n.tone} onChange={(v) => void set('nudges.tone', v)} />
      </Row>
      <p className="callout my-3 text-small" data-testid="tone-example">
        <span className="text-fg-2">{t.setToneExample}</span> «{TONE_EXAMPLE[n.tone] ?? ''}»
      </p>
      <Row title={t.setFrequency} hint={t.setFrequencyHint}>
        <NativeSelect aria-label={t.setFrequency} value={n.stalled_frequency} onChange={(e) => void set('nudges.stalled_frequency', e.target.value)}>
          {FREQUENCIES.map(([v, l]) => (
            <option key={v} value={v}>
              {l}
            </option>
          ))}
        </NativeSelect>
      </Row>
      <Row title={t.setStalledDays} hint={t.setStalledDaysHint}>
        <NumberField label={t.setStalledDays} value={n.stalled_after_days} min={1} max={365} onCommit={(v) => void set('nudges.stalled_after_days', v)} />
        <span className="text-small text-fg-2">{t.setDays}</span>
      </Row>
      <Row title={t.setActionReminders} hint={t.setActionRemindersHint}>
        <Seg label={t.setActionReminders} options={ACTION_REMINDERS} value={n.action_reminders} onChange={(v) => void set('nudges.action_reminders', v)} />
        {n.action_reminders === 'before' && (
          <NumberField label={t.setLead} value={n.action_lead_min} min={1} max={1440} onCommit={(v) => void set('nudges.action_lead_min', v)} />
        )}
      </Row>
      <Row title={t.setQuietHours} hint={t.setQuietHoursHint}>
        <TimeField label={t.setQuietFrom} value={n.quiet_hours.from} onCommit={(v) => void set('nudges.quiet_hours.from', v)} />
        <span aria-hidden>–</span>
        <TimeField label={t.setQuietTo} value={n.quiet_hours.to} onCommit={(v) => void set('nudges.quiet_hours.to', v)} />
      </Row>
      <Row title={t.setQuietDays} hint={t.setQuietDaysHint}>
        <div className="seg" role="group" aria-label={t.setQuietDays}>
          {DAYS.map(([v, l]) => (
            <button
              key={v}
              type="button"
              aria-pressed={n.quiet_days.includes(v)}
              onClick={() => void set('nudges.quiet_days', toggle(n.quiet_days, v, !n.quiet_days.includes(v)))}
            >
              {l}
            </button>
          ))}
        </div>
      </Row>
      <Row title={t.setLimit} hint={t.setLimitHint}>
        <NumberField label={t.setLimit} value={n.daily_limit} min={0} max={50} onCommit={(v) => void set('nudges.daily_limit', v)} />
      </Row>
      <Row title={t.setCapacity} hint={t.setCapacityHint}>
        <NumberField label={t.setCapacity} value={n.weekly_capacity_h} min={1} max={120} onCommit={(v) => void set('nudges.weekly_capacity_h', v)} />
      </Row>
      <Row title={t.setChannels} hint={t.setChannelsHint}>
        <fieldset className="m-0 flex flex-wrap gap-3 border-0 p-0">
          <legend className="sr-only">{t.setChannels}</legend>
          {CHANNELS.map(([v, l]) => (
            <label key={v} className="inline-flex items-center gap-1.5">
              <input
                type="checkbox"
                checked={n.channels.includes(v)}
                onChange={(e) => void set('nudges.channels', toggle(n.channels, v, e.target.checked))}
              />
              {l}
            </label>
          ))}
        </fieldset>
      </Row>
      {error && <ErrorLine text={error} />}
      <p className="mt-3 mb-0 text-small text-fg-2">{t.setGoalRules}</p>
      <RemindersSection />
    </section>
  )
}

/** Memory and backup: `backup.enabled`, the last commit, «now», and the memory debug screen. */
export function BackupSection() {
  const { settings } = useData()
  const { set, error } = useSetting()
  const [status, setStatus] = useState<BackupStatus | null>(null)
  const [statusError, setStatusError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const enabled = (settings.values?.backup as { enabled?: boolean } | undefined)?.enabled ?? true
  useEffect(() => {
    invoke('backup_status').then(setStatus, (e) => setStatusError(commandError(e)))
  }, [])
  const now = async () => {
    setBusy(true)
    setStatusError(null)
    try {
      const d = await invoke('backup_now')
      toast({ title: d.committed ? t.bkDone(d.facts) : t.bkNothing, variant: 'success' })
      setStatus(await invoke('backup_status'))
    } catch (e) {
      setStatusError(commandError(e))
    } finally {
      setBusy(false)
    }
  }
  return (
    <section aria-label={t.setBackup}>
      <Row title={t.bkEnabled} hint={t.bkEnabledHint}>
        <Switch aria-label={t.bkEnabled} checked={enabled} onCheckedChange={(on) => void set('backup.enabled', on)} />
      </Row>
      {error && <ErrorLine text={error} />}
      {status && (
        <>
          <Row title={t.bkLast} hint={status.last_commit ? `${momentText(status.last_commit.time)} · ${status.last_commit.message}` : t.bkNone}>
            <Button size="sm" onClick={() => void now()} disabled={busy || !enabled}>
              {t.bkNow}
            </Button>
          </Row>
          <Row
            title={t.bkRemote}
            hint={
              status.remote
                ? `${status.remote}${status.unpushed ? ` · ${t.bkUnpushed(status.unpushed)}` : ''}${status.push_error ? ` · ${status.push_error}` : ''}`
                : t.bkNoRemote
            }
          >
            {null}
          </Row>
          {status.error && <ErrorLine text={status.error} />}
        </>
      )}
      {statusError && <ErrorLine text={statusError} />}
      <Row title={t.bkReindex} hint={t.bkReindexHint}>
        <Button size="sm" onClick={() => navigate({ page: 'memdebug' })}>
          {t.bkOpenDebug}
        </Button>
      </Row>
    </section>
  )
}

/** MCP: `mcp.allow_propose` and the request log. */
export function McpSection() {
  const { settings } = useData()
  const { set, error } = useSetting()
  const propose = Boolean((settings.values?.mcp as { allow_propose?: boolean } | undefined)?.allow_propose)
  return (
    <section aria-label={t.setMcp}>
      <p className="mt-0 mb-1 text-fg-2">{t.setMcpLead}</p>
      <Row title={t.mcpPropose} hint={t.mcpProposeHint}>
        <Switch aria-label={t.mcpPropose} checked={propose} onCheckedChange={(on) => void set('mcp.allow_propose', on)} />
      </Row>
      {error && <ErrorLine text={error} />}
      <Row title={t.mcpLog} hint={t.mcpLogHint}>
        <Button size="sm" onClick={() => navigate({ page: 'mcp' })}>
          {t.mcpOpenLog}
        </Button>
      </Row>
    </section>
  )
}

/** Voice (changes add-tts, simplify-voice-ux): natural voices to download, the voices for
 * Russian and English text, the rate and a sample; «Отправлять сразу» for dictation. */
export function VoiceSection() {
  const { settings } = useData()
  const { set, error } = useSetting()
  const [voices, setVoices] = useState<VoiceList | null>(null)
  const [loadError, setLoadError] = useState<string | null>(null)
  const load = () =>
    invoke('speech_voices')
      .then(setVoices)
      .catch((e) => setLoadError(commandError(e)))
  useEffect(() => {
    void load()
  }, [])
  const catalog = voices?.catalog ?? []
  const downloading = catalog.some((v) => v.state === 'downloading')
  // progress while a voice downloads
  useEffect(() => {
    if (!downloading) return
    const timer = setInterval(() => void load(), 700)
    return () => clearInterval(timer)
  }, [downloading])
  const sp = (settings.values?.speech ?? {}) as { voice?: string | null; voice_en?: string | null; rate?: number }
  const vi = (settings.values?.voice_input ?? {}) as { auto_send?: boolean }
  const rate = sp.rate ?? 180
  const list = voices?.voices ?? []
  const nameOf = (id: string | null | undefined) => list.find((v) => v.id === id)?.name ?? id ?? ''
  const options = (lang: string, current: string | null | undefined) => {
    const own = list.filter((v) => v.lang === lang)
    // a saved voice that is no longer installed stays visible
    if (current && !list.some((v) => v.id === current)) own.push({ id: current, name: current, lang })
    return own.map((v) => (
      <option key={v.id} value={v.id}>
        {v.name}
      </option>
    ))
  }
  const download = (id: string) =>
    invoke('speech_voice_download', { voice: id })
      .then(setVoices)
      .catch((e) => setLoadError(commandError(e)))
  const chosen = (v: { id: string; lang: string }) =>
    v.lang === 'ru' ? (sp.voice ?? voices?.default_voice) === v.id : (sp.voice_en ?? voices?.default_voice_en) === v.id
  const unavailable = !voices || (Boolean(voices.unavailable) && !list.length)
  return (
    <section aria-label={t.setVoice}>
      <p className="mt-0 mb-1 text-fg-2">{t.voiceLead}</p>
      {voices?.unavailable && <ErrorLine text={voices.unavailable} />}
      {loadError && <ErrorLine text={loadError} />}
      {catalog.length > 0 && (
        <>
          <h3 className="mt-2 mb-0 text-body font-semibold">{t.voiceNatural}</h3>
          <p className="m-0 text-small text-fg-2">{t.voiceNaturalHint(Math.round((voices?.engine_bytes ?? 0) / 1_000_000))}</p>
          <ul className="tts-voices" aria-label={t.voiceNatural}>
            {catalog.map((v) => {
              const pct = v.total ? Math.floor((v.downloaded * 100) / v.total) : 0
              const label = `${v.name} — ${t.voiceKind(v.gender, v.lang)}`
              return (
                <li key={v.id} className="tts-voice" data-chosen={v.state === 'ready' && chosen(v)} data-testid={`tts-${v.id}`}>
                  <span className="tts-voice-name">
                    <b className="font-medium">{v.name}</b> <span className="text-small text-fg-2">{t.voiceKind(v.gender, v.lang)}</span>
                  </span>
                  {v.state === 'ready' ? (
                    <>
                      <Button size="sm" aria-label={t.voiceListen(v.name)} onClick={() => void speak(v.lang === 'ru' ? t.voiceSample : t.voiceSampleEn, 'settings', v.id)}>
                        {t.voiceTry}
                      </Button>
                      {chosen(v) ? (
                        <span className="text-small text-fg-2">{t.voiceChosen}</span>
                      ) : (
                        <Button size="sm" variant="primary" aria-label={t.voiceChooseLabel(v.name)} onClick={() => void set(v.lang === 'ru' ? 'speech.voice' : 'speech.voice_en', v.id)}>
                          {t.voiceChoose}
                        </Button>
                      )}
                    </>
                  ) : v.state === 'downloading' ? (
                    <span className="flex items-center gap-2">
                      <span
                        className="voice-progress w-24"
                        role="progressbar"
                        aria-label={t.voiceDownloading(v.name)}
                        aria-valuemin={0}
                        aria-valuemax={100}
                        aria-valuenow={pct}
                      >
                        <span style={{ width: `${pct}%` }} />
                      </span>
                      <span className="text-small text-fg-2">{pct}%</span>
                    </span>
                  ) : (
                    <Button size="sm" aria-label={`${v.state === 'failed' ? t.voiceRetry : t.voiceDownload} ${label}`} onClick={() => void download(v.id)}>
                      {v.state === 'failed' ? t.voiceRetry : `${t.voiceDownload} · ${Math.round(v.bytes / 1_000_000)} МБ`}
                    </Button>
                  )}
                  {v.state === 'failed' && v.error && <span className="sr-only">{v.error}</span>}
                </li>
              )
            })}
          </ul>
          {catalog
            .filter((v) => v.state === 'failed' && v.error)
            .map((v) => (
              <ErrorLine key={v.id} text={`${v.name}: ${v.error}`} />
            ))}
        </>
      )}
      <Row title={t.voiceRu} hint={t.voiceRuHint}>
        <NativeSelect
          aria-label={t.voiceRu}
          value={sp.voice ?? ''}
          disabled={unavailable}
          onChange={(e) => void set('speech.voice', e.target.value || null)}
        >
          <option value="">{voices?.default_voice ? `${t.voiceAuto}: ${nameOf(voices.default_voice)}` : t.voiceAuto}</option>
          {options('ru', sp.voice)}
        </NativeSelect>
      </Row>
      <Row title={t.voiceEn} hint={t.voiceEnHint}>
        <NativeSelect
          aria-label={t.voiceEn}
          value={sp.voice_en ?? ''}
          disabled={unavailable}
          onChange={(e) => void set('speech.voice_en', e.target.value || null)}
        >
          <option value="">{voices?.default_voice_en ? `${t.voiceAuto}: ${nameOf(voices.default_voice_en)}` : t.voiceSystem}</option>
          {options('en', sp.voice_en)}
        </NativeSelect>
      </Row>
      <Row title={t.voiceRate} hint={t.voiceRateHint}>
        <NumberField label={t.voiceRate} value={rate} min={80} max={400} onCommit={(n) => void set('speech.rate', n)} />
        <Button size="sm" disabled={unavailable} onClick={() => void speak(t.voiceSample, 'settings')}>
          {t.voiceTry}
        </Button>
      </Row>
      <Row title={t.voiceAutoSend} hint={t.voiceAutoSendHint}>
        <Switch aria-label={t.voiceAutoSend} checked={vi.auto_send === true} onCheckedChange={(on) => void set('voice_input.auto_send', on)} />
      </Row>
      {error && <ErrorLine text={error} />}
      <p className="m-0 py-1 text-small text-fg-2">
        {t.voiceMore}
        {voices?.engine && ` ${t.voiceEngine(voices.engine)}.`}
      </p>
    </section>
  )
}
