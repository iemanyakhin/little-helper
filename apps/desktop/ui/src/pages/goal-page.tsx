import { ChevronLeft } from 'lucide-react'
import { useState, type FormEvent } from 'react'
import { navigate } from '@/app/route'
import { Extended } from '@/app/mode'
import { ErrorLine, useLoad } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Textarea } from '@/components/ui/textarea'
import { toast } from '@/components/ui/toast'
import { invoke } from '@/lib/api'
import { useData } from '@/app/data'
import { NativeSelect } from '@/components/ui/native-select'
import { CHANNELS, FREQUENCIES, nudgesOf, rm, TONES, type GoalNudges } from '@/lib/reminders'
import { commandError } from '@/lib/chat/format'
import { dayText, g, krValue, shortDay, type Analysis, type GoalDetail, type KeyResultProgress } from '@/lib/goals'
import { plural, t } from '@/strings'
import { Progress, toneOf } from './goals-page'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { PlanPanel } from '@/components/lh/gantt'
import { FlowsPanel } from '@/components/lh/sankey'
import { fl, pl } from '@/lib/plan'

/**
 * Progress chart card (prototype goal.html): the metric key result with the longest history as
 * a line over its check-ins, the target as a dashed line. Values are the daemon's.
 */
export function ProgressChart({ krs }: { krs: KeyResultProgress[] }) {
  const k = krs
    .filter((x) => x.kind === 'metric' && x.target != null && x.history.length >= 2)
    .sort((a, b) => b.history.length - a.history.length)[0]
  if (!k) {
    const metric = krs.some((x) => x.kind === 'metric')
    return metric ? <p className="mt-3 mb-0 text-small text-fg-2">{gc.chartLater}</p> : null
  }
  const vals = k.history
  const target = k.target!
  const lo = Math.min(k.start ?? 0, target, ...vals)
  const hi = Math.max(k.start ?? 0, target, ...vals)
  const w = 300
  const h = 80
  const y = (v: number) => (hi === lo ? h / 2 : h - ((v - lo) / (hi - lo)) * h)
  const x = (i: number) => (i / (vals.length - 1)) * w
  const pts = vals.map((v, i) => `${x(i)},${y(v)}`).join(' ')
  const last = vals[vals.length - 1]
  const unit = k.unit ? ` ${k.unit}` : ''
  return (
    <div className="lh-card chart-card mt-4" data-testid="progress-chart">
      <div className="between text-small">
        <b className="font-medium">
          {k.title}
          {k.trend && `: ${g.trend(k.trend)}`}
        </b>
        <span className="text-fg-2">{gc.chartAside(vals.length)}</span>
      </div>
      <svg
        className="chart"
        viewBox={`-4 -4 ${w + 8} ${h + 8}`}
        preserveAspectRatio="none"
        role="img"
        aria-label={gc.chartLabel(k.title, vals.map((v) => g.value(v)).join(' → '), `${g.value(target)}${unit}`)}
      >
        <line x1={0} x2={w} y1={y(target)} y2={y(target)} style={{ stroke: 'var(--lh-border-strong)' }} strokeWidth={1.5} strokeDasharray="4 4" />
        <polyline points={pts} fill="none" style={{ stroke: 'var(--lh-accent-solid)' }} strokeWidth={2} />
        <circle cx={x(vals.length - 1)} cy={y(last)} r={3.5} style={{ fill: 'var(--lh-accent-solid)' }} />
      </svg>
      <div className="src">{gc.chartSource}</div>
    </div>
  )
}

const gc = {
  chartLater: 'График появится после двух отметок показателя.',
  chartAside: (n: number) => `${n} ${plural(n, 'отметка', 'отметки', 'отметок')} · пунктир — цель`,
  chartLabel: (title: string, values: string, target: string) => `${title} по отметкам: ${values}; цель — ${target}`,
  chartSource: 'Источник: ваши отметки.',
}

/**
 * «Напоминания по цели» (add-reminders 5.3): as in settings, or the goal's own tone, frequency
 * and channels (`/v1/goals/{id}/nudges`); an absent field follows the settings.
 */
export function GoalNudgesControl({ goalId }: { goalId: string }) {
  const { settings } = useData()
  const { data, setData, error } = useLoad(() => invoke('goal_nudges', { id: goalId }), goalId)
  const [draft, setDraft] = useState<GoalNudges | null>(null)
  const [saveError, setSaveError] = useState<string | null>(null)
  if (!data) return error ? <ErrorLine text={error} /> : null
  const base = nudgesOf(settings)
  const own = draft !== null || Boolean(data.tone || data.frequency || data.channels)
  const cur: Required<GoalNudges> = {
    tone: draft?.tone ?? data.tone ?? base.tone,
    frequency: draft?.frequency ?? data.frequency ?? base.stalled_frequency,
    channels: draft?.channels ?? data.channels ?? base.channels,
  }
  const save = async (n: GoalNudges) => {
    setSaveError(null)
    try {
      setData(await invoke('set_goal_nudges', { id: goalId, nudges: n }))
      setDraft(null)
      toast({ title: rm.goalSaved, variant: 'success' })
    } catch (x) {
      setSaveError(commandError(x))
    }
  }
  const edit = (p: GoalNudges) => setDraft({ ...cur, ...p })
  return (
    <section aria-label={rm.goalTitle} className="mb-4" data-testid="goal-nudges">
      <div className="flex flex-wrap items-center gap-2">
        <span className="text-small text-fg-2">{rm.goalMode}:</span>
        <NativeSelect
          aria-label={rm.goalTitle}
          value={own ? 'own' : 'settings'}
          onChange={(e) => (e.target.value === 'own' ? setDraft({ ...cur }) : void save({}))}
        >
          <option value="settings">{rm.asSettings}</option>
          <option value="own">{rm.own}</option>
        </NativeSelect>
      </div>
      {own && (
        <div className="lh-card stack mt-2">
          <label className="flex items-center justify-between gap-3">
            <span>{rm.tone}</span>
            <NativeSelect value={cur.tone} onChange={(e) => edit({ tone: e.target.value })}>
              {TONES.map(([v, l]) => (
                <option key={v} value={v}>
                  {l}
                </option>
              ))}
            </NativeSelect>
          </label>
          <label className="flex items-center justify-between gap-3">
            <span>{rm.frequency}</span>
            <NativeSelect value={cur.frequency} onChange={(e) => edit({ frequency: e.target.value })}>
              {FREQUENCIES.map(([v, l]) => (
                <option key={v} value={v}>
                  {l}
                </option>
              ))}
            </NativeSelect>
          </label>
          <fieldset className="m-0 flex flex-wrap items-center gap-3 border-0 p-0">
            <legend className="float-left mr-3 p-0">{rm.channels}</legend>
            {CHANNELS.map(([v, l]) => (
              <label key={v} className="inline-flex items-center gap-1.5">
                <input
                  type="checkbox"
                  checked={cur.channels.includes(v)}
                  onChange={(e) =>
                    edit({ channels: e.target.checked ? [...cur.channels, v] : cur.channels.filter((c) => c !== v) })
                  }
                />
                {l}
              </label>
            ))}
          </fieldset>
          {saveError && <ErrorLine text={saveError} />}
          {draft && (
            <div className="btn-row">
              <Button size="sm" variant="primary" onClick={() => void save(draft)}>
                {t.save}
              </Button>
              <Button size="sm" variant="ghost" onClick={() => setDraft(null)}>
                {g.cancel}
              </Button>
            </div>
          )}
        </div>
      )}
    </section>
  )
}

function CheckinForm({ goalId, k, onSaved }: { goalId: string; k: KeyResultProgress; onSaved: (d: GoalDetail) => void }) {
  const [value, setValue] = useState('')
  const [error, setError] = useState<string | null>(null)
  const send = async (checkin: { value?: number; done?: boolean }) => {
    try {
      const o = await invoke('goal_checkin', { id: goalId, checkin: { kr: k.id, ...checkin } })
      setValue('')
      setError(null)
      toast({ title: g.checkinSaved, variant: 'success' })
      onSaved(o.detail)
    } catch (x) {
      setError(commandError(x))
    }
  }
  if (k.kind !== 'metric')
    return (
      <Button size="sm" onClick={() => void send({ done: !k.done })}>
        {k.done ? 'Вернуть' : g.checkinDone}
      </Button>
    )
  const submit = (e: FormEvent) => {
    e.preventDefault()
    const n = Number(value.replace(',', '.'))
    if (value.trim() && Number.isFinite(n)) void send({ value: n })
  }
  return (
    <form className="flex items-center gap-2" onSubmit={submit} aria-label={g.checkinValue(k.title)}>
      <Input
        className="w-24"
        inputMode="decimal"
        value={value}
        onChange={(e) => setValue(e.target.value)}
        aria-label={g.checkinValue(k.title)}
        placeholder={g.value(k.current)}
      />
      <Button size="sm" type="submit" disabled={!value.trim()}>
        {g.checkin}
      </Button>
      {error && <ErrorLine text={error} />}
    </form>
  )
}

function ProposalCard({ a, onDecided }: { a: Analysis; onDecided: (d: GoalDetail) => void }) {
  const p = a.proposal
  const [error, setError] = useState<string | null>(null)
  const decide = async (accept: boolean, refined = false) => {
    try {
      const d = accept
        ? await invoke('goal_accept', { id: a.goal_id, analysis: a.id, accept: { use_refined_title: refined } })
        : await invoke('goal_reject', { id: a.goal_id, analysis: a.id })
      toast({ title: accept ? g.accepted : g.rejected, variant: accept ? 'success' : 'neutral' })
      onDecided(d)
    } catch (x) {
      setError(commandError(x))
    }
  }
  return (
    <div className="lh-card stack" data-testid="proposal" aria-label={g.proposal}>
      <div className="between">
        <b className="font-medium">{g.proposal}</b>
        <Badge variant="info">{a.model}</Badge>
      </div>
      {p.refined_title && (
        <p className="m-0">
          <span className="text-fg-2">{g.refined}</span> {p.refined_title}
          {p.alternatives.length > 0 && (
            <span className="text-small text-fg-2">
              {' '}
              ({g.or}: {p.alternatives.join('; ')})
            </span>
          )}
        </p>
      )}
      {p.target?.value && (
        <p className="m-0">
          <span className="text-fg-2">{g.deadline}</span> {dayText(p.target.value)} («{p.target.text}»)
        </p>
      )}
      {p.key_results.length > 0 && (
        <div>
          <span className="text-fg-2">{g.krs}</span>
          <ul className="m-0 pl-5">
            {p.key_results.map((k) => (
              <li key={k.title}>
                {k.kind === 'metric'
                  ? `${k.title}: ${g.value(k.start)} → ${g.value(k.target)}${k.unit ? ` ${k.unit}` : ''}`
                  : `${k.title} (веха)`}
              </li>
            ))}
          </ul>
        </div>
      )}
      {p.obstacles.length > 0 && (
        <p className="m-0">
          <span className="text-fg-2">{g.obstacles}</span> {p.obstacles.join('; ')}
        </p>
      )}
      {p.if_then.map((x) => (
        <p key={x.if} className="m-0">
          {g.ifThen(x)}
        </p>
      ))}
      {p.checks.length > 0 && (
        <div className="flex flex-wrap gap-1">
          {p.checks.map((c) => (
            <Badge key={c.id} variant={c.ok ? 'success' : 'warning'} title={c.note}>
              {c.ok ? '✓' : '✗'} {c.id}
            </Badge>
          ))}
        </div>
      )}
      {p.next_action && (
        <p className="m-0">
          <span className="text-fg-2">{g.nextAction}</span> {p.next_action.title}
          {p.next_action.context && <span className="chip ctx ml-1">{p.next_action.context}</span>}
          {p.next_action.estimate_min && <span className="text-small text-fg-2"> · {p.next_action.estimate_min} мин</span>}
          {p.next_action.due?.value && <span className="chip date ml-1">{shortDay(p.next_action.due.value)}</span>}
        </p>
      )}
      {p.questions.length > 0 && (
        <p className="m-0 text-small text-fg-2">
          {g.questions} {p.questions.join(' ')}
        </p>
      )}
      {(a.warnings ?? []).map((w) => (
        <p key={w} className="m-0 text-small text-warning-fg">
          {g.warning} {w}
        </p>
      ))}
      {error && <ErrorLine text={error} />}
      <div className="btn-row">
        <Button variant="primary" onClick={() => void decide(true)}>
          {g.accept}
        </Button>
        {p.refined_title && <Button onClick={() => void decide(true, true)}>{g.acceptRefined}</Button>}
        <Button variant="ghost" onClick={() => void decide(false)}>
          {g.reject}
        </Button>
      </div>
    </div>
  )
}

function ReflectionForm({ d, onSaved, onCancel }: { d: GoalDetail; onSaved: (d: GoalDetail) => void; onCancel: () => void }) {
  const [answers, setAnswers] = useState<string[]>(d.reflection_questions.map(() => ''))
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const submit = async (e: FormEvent) => {
    e.preventDefault()
    setBusy(true)
    try {
      const o = await invoke('goal_reflect', {
        id: d.goal.id,
        reflection: {
          answers: d.reflection_questions
            .map((question, i) => ({ question, answer: answers[i].trim() }))
            .filter((x) => x.answer),
        },
      })
      toast({ title: g.reflectSaved, variant: 'success' })
      onSaved(o.detail)
    } catch (x) {
      setError(commandError(x))
    } finally {
      setBusy(false)
    }
  }
  return (
    <form className="lh-card stack" aria-label={g.reflect} onSubmit={(e) => void submit(e)}>
      {d.reflection_questions.map((q, i) => (
        <label key={q} className="block">
          <span className="font-medium">{q}</span>
          <Textarea
            rows={2}
            value={answers[i]}
            onChange={(e) => setAnswers((a) => a.map((x, j) => (j === i ? e.target.value : x)))}
          />
        </label>
      ))}
      {error && <ErrorLine text={error} />}
      <div className="btn-row">
        <Button type="submit" variant="primary" disabled={busy || !answers.some((a) => a.trim())}>
          {g.reflectSave}
        </Button>
        <Button variant="ghost" onClick={onCancel}>
          {g.cancel}
        </Button>
      </div>
    </form>
  )
}

/**
 * A goal (prototype goal.html): one feed — analysis → next steps → progress → reflection.
 * Percentages, plan, trend, dates and the reflection schedule are the daemon's.
 */
export function GoalPage({ id }: { id: string }) {
  const { data: d, setData, error } = useLoad(() => invoke('goal_get', { id }), id)
  const [analyzing, setAnalyzing] = useState(false)
  const [analysisError, setAnalysisError] = useState<string | null>(null)
  const [reflecting, setReflecting] = useState(false)
  const [doneError, setDoneError] = useState<string | null>(null)
  const [tab, setTab] = useState('overview')

  const analyze = async () => {
    setAnalyzing(true)
    setAnalysisError(null)
    try {
      await invoke('goal_analyze', { id })
      setData(await invoke('goal_get', { id }))
    } catch (x) {
      setAnalysisError(commandError(x))
    } finally {
      setAnalyzing(false)
    }
  }
  const completeNext = async (taskId: string) => {
    try {
      await invoke('task_complete', { id: taskId })
      setData(await invoke('goal_get', { id }))
    } catch (x) {
      setDoneError(commandError(x))
    }
  }

  const back = (
    <Button variant="ghost" size="sm" className="-ml-2" onClick={() => navigate({ page: 'goals' })}>
      <ChevronLeft aria-hidden className="size-3.5" strokeWidth={1.5} />
      {g.back}
    </Button>
  )
  if (!d)
    return (
      <div className="screen center">
        {back}
        {error ? <ErrorLine text={error} /> : <p className="text-fg-2">…</p>}
      </div>
    )
  const s = d
  const [label, variant] = g.status(s.progress, s.goal.status)
  const pending = s.analyses.find((a) => a.status === 'pending')
  const lastChecks = s.analyses.find((a) => a.status === 'accepted')?.proposal.checks ?? []
  const kind = [
    g.level(s.goal.level),
    g.area(s.goal.area),
    s.goal.target?.value ? g.until(dayText(s.goal.target.value)) : null,
    `${g.framework(s.framework_title)}`,
  ]
    .filter(Boolean)
    .join(' · ')
  return (
    <div className="screen center">
      {back}
      <div className="screen-head mt-3">
        <div className="min-w-0">
          <h1 className="t-title">{s.goal.title}</h1>
          <div className="mt-2 flex flex-wrap items-center gap-2">
            <Badge variant={variant}>{label}</Badge>
            <span className="text-small text-fg-2">{kind}</span>
          </div>
        </div>
      </div>
      <GoalNudgesControl goalId={s.goal.id} />
      <Tabs value={tab} onValueChange={setTab} className="mt-4">
        <TabsList>
          <TabsTrigger value="overview">{g.tabOverview}</TabsTrigger>
          <TabsTrigger value="plan">{pl.tab}</TabsTrigger>
        </TabsList>
        <TabsContent value="plan">{tab === 'plan' && <PlanPanel scope="goal" id={s.goal.id} />}</TabsContent>
        <TabsContent value="overview">
      <div className="goal-feed">
        <section aria-label={g.analysis}>
          <h2 className="t-section">
            <span className="n">1</span>
            {g.analysis}
          </h2>
          <div className="stack mt-3">
            {s.goal.why && (
              <p className="m-0">
                <span className="text-fg-2">{g.why}</span> {s.goal.why}
              </p>
            )}
            {lastChecks.length > 0 && (
              <div className="flex flex-wrap gap-1">
                {lastChecks.map((c) => (
                  <Badge key={c.id} variant={c.ok ? 'success' : 'warning'}>
                    {c.ok ? '✓' : '✗'} {c.id}
                  </Badge>
                ))}
              </div>
            )}
            {s.goal.if_then.map((x) => (
              <p key={x.if} className="m-0">
                {g.ifThen(x)}
              </p>
            ))}
            {pending ? (
              <ProposalCard a={pending} onDecided={setData} />
            ) : (
              <>
                <p className="m-0 text-small text-fg-2">{g.analysisLead}</p>
                <div className="btn-row">
                  <Button onClick={() => void analyze()} disabled={analyzing}>
                    {analyzing ? g.analyzing : g.analyze}
                  </Button>
                </div>
              </>
            )}
            {analysisError && <ErrorLine text={analysisError} />}
          </div>
        </section>
        <section aria-label={g.steps}>
          <h2 className="t-section">
            <span className="n">2</span>
            {g.steps}
          </h2>
          <div className="mt-3">
            {s.next_action ? (
              <ul className="list" aria-label={g.steps}>
                <li className="lh-row">
                  <input
                    type="checkbox"
                    className="lh-check"
                    aria-label={t.markDone(s.next_action.title)}
                    onChange={() => void completeNext(s.next_action!.id)}
                  />
                  <span className="title">{s.next_action.title}</span>
                  <span className="meta">
                    {s.next_action.contexts.map((c) => (
                      <span key={c} className="chip ctx">
                        {c}
                      </span>
                    ))}
                    {s.next_action.estimate_min && <span>{s.next_action.estimate_min} мин</span>}
                    {s.next_action.due?.value && <span className="chip date">{shortDay(s.next_action.due.value)}</span>}
                  </span>
                </li>
              </ul>
            ) : (
              <p className="callout warn m-0 text-small">{g.noSteps}</p>
            )}
            {doneError && <ErrorLine text={doneError} />}
          </div>
        </section>
        <section aria-label={g.progress}>
          <h2 className="t-section">
            <span className="n">3</span>
            {g.progress}
          </h2>
          <div className="mt-3">
            <div className="between text-small">
              <span>
                <b className="font-medium">{s.progress.percent != null ? `${s.progress.percent}%` : '—'}</b>
                {s.progress.expected_percent != null && <span className="text-fg-2"> · {g.plan(s.progress.expected_percent)}</span>}
              </span>
              <span className="text-fg-2">{g.trend(s.progress.trend)}</span>
            </div>
            <div className="mt-1.5">
              <Progress percent={s.progress.percent} tone={toneOf(s)} label={g.progressOf(s.goal.title, s.progress.percent ?? 0)} />
            </div>
            {s.progress.stalled && (
              <p className="mt-2 mb-0 text-small text-warning-fg">{g.stalled(s.progress.days_without_movement)}</p>
            )}
            {!s.key_results.length && <p className="mt-3 mb-0 text-small text-fg-2">{g.noKrs}</p>}
            <div className="mt-3">
              {s.key_results.map((k) => (
                <div key={k.id} data-testid="kr">
                  <div className="kr">
                    <span>
                      {k.title}
                      {k.trend && <span className="text-small text-fg-2"> {g.trend(k.trend)}</span>}
                    </span>
                    <Progress percent={k.percent} tone={null} label={g.progressOf(k.title, k.percent ?? 0)} />
                    <span className="num">{krValue(k)}</span>
                  </div>
                  <div className="flex items-center justify-between gap-3 pb-2">
                    <CheckinForm goalId={s.goal.id} k={k} onSaved={setData} />
                  </div>
                </div>
              ))}
            </div>
            <ProgressChart krs={s.key_results} />
            <Extended>
              {s.checkins.length > 0 && (
                <p className="mt-2 mb-0 text-small text-fg-2">
                  {g.history(Math.min(5, s.checkins.length))}:{' '}
                  {s.checkins
                    .slice(0, 5)
                    .map((c) => `${shortDay(c.date)} — ${c.value != null ? g.value(c.value) : c.done ? 'готово' : 'не готово'}`)
                    .join('; ')}
                </p>
              )}
            </Extended>
          </div>
        </section>
        <section aria-label={g.reflectionTitle}>
          <h2 className="t-section">
            <span className="n">4</span>
            {g.reflectionTitle}
          </h2>
          <div className="stack mt-3">
            <FlowsPanel goal={s.goal.id} initialPeriod="month" title={fl.goalTitle} lead={fl.goalLead} />
            {!s.reflections.length && <p className="m-0 text-fg-2">{g.noReflections}</p>}
            {s.reflections.slice(0, 5).map((r) => (
              <div key={r.id} className="stack" data-testid="reflection">
                <div className="text-small text-fg-2">{shortDay(r.date)}</div>
                <p className="m-0">{r.summary ?? g.noSummary}</p>
                {r.answers.map((qa) => (
                  <p key={qa.question} className="m-0 text-small">
                    <b className="font-medium">{qa.question}</b> {qa.answer}
                  </p>
                ))}
              </div>
            ))}
            {reflecting ? (
              <ReflectionForm
                d={s}
                onCancel={() => setReflecting(false)}
                onSaved={(nd) => {
                  setReflecting(false)
                  setData(nd)
                }}
              />
            ) : (
              <div className="btn-row">
                <Button variant={s.progress.reflection_due ? 'primary' : 'secondary'} onClick={() => setReflecting(true)}>
                  {g.reflect}
                </Button>
                {s.progress.next_reflection && (
                  <span className="text-small text-fg-2">
                    {g.nextReflection(shortDay(s.progress.next_reflection), s.progress.reflection_due)}
                  </span>
                )}
              </div>
            )}
          </div>
        </section>
        <Extended>
          <section aria-label="Расписание рефлексий">
            <pre className="m-0 text-small text-fg-2">{`framework: ${s.goal.framework}   review: ${s.progress.review_rrule}`}</pre>
          </section>
        </Extended>
      </div>
        </TabsContent>
      </Tabs>
    </div>
  )
}
