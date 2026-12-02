import { useState, type FormEvent } from 'react'
import { navigate } from '@/app/route'
import { Extended } from '@/app/mode'
import { Empty, ErrorLine, Page, Table, Td, Th, useLoad } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { invoke } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { FRAMEWORKS, dayText, g, krValue, shortDay, type GoalSummary, type NewGoal } from '@/lib/goals'
import { cn } from '@/lib/utils'

/** A progress bar with its percent for screen readers (prototype `.progress`). */
export function Progress({ percent, tone, label }: { percent?: number; tone?: 'warn' | 'muted' | null; label: string }) {
  const p = percent ?? 0
  return (
    <div
      className={cn('progress', tone)}
      role="progressbar"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={percent ?? undefined}
    >
      <i style={{ width: `${p}%` }} />
    </div>
  )
}

/** Tone of a goal's bar: warning when behind, muted when not active. */
export const toneOf = (s: GoalSummary) =>
  s.goal.status !== 'active' ? 'muted' : s.progress.schedule === 'behind' ? 'warn' : null

function GoalCard({ s }: { s: GoalSummary }) {
  const [label, variant] = g.status(s.progress, s.goal.status)
  const kind = [g.level(s.goal.level), g.area(s.goal.area), s.goal.target?.value ? g.until(dayText(s.goal.target.value)) : null]
    .filter(Boolean)
    .join(' · ')
  const first = s.key_results[0]
  const trend = g.trend(s.progress.trend)
  return (
    <button
      type="button"
      className="lh-card goal-card click text-left"
      data-testid="goal-card"
      onClick={() => navigate({ page: 'goal', goalId: s.goal.id })}
    >
      <div className="between">
        <h3>{s.goal.title}</h3>
        <Badge variant={variant}>{label}</Badge>
      </div>
      <span className="text-small text-fg-2">{kind}</span>
      <div>
        <Progress percent={s.progress.percent} tone={toneOf(s)} label={g.progressOf(s.goal.title, s.progress.percent ?? 0)} />
        <div className="between mt-1.5 text-small">
          <span>
            {s.progress.percent != null ? `${s.progress.percent}%` : '—'}
            {first ? ` · ${first.title}: ${krValue(first)}` : ''}
          </span>
          <span className="shrink-0 whitespace-nowrap text-fg-2 tabular">
            {trend && (
              <span className="mr-2" title={trend} aria-label={trend}>
                {g.trendArrow(s.progress.trend)}
              </span>
            )}
            {s.progress.expected_percent != null && g.plan(s.progress.expected_percent)}
          </span>
        </div>
      </div>
      {s.progress.needs_next_action ? (
        <div className="callout warn text-small">{g.noNext}</div>
      ) : (
        <div className="text-small">
          <span className="text-fg-2">{g.next}</span> {s.next_action?.title ?? '—'}
        </div>
      )}
      {s.progress.stalled && <div className="text-small text-warning-fg">{g.stalled(s.progress.days_without_movement)}</div>}
      <div className="text-small text-fg-2">
        {g.reflection}{' '}
        {s.progress.next_reflection
          ? s.progress.reflection_due
            ? g.reflectionDue
            : shortDay(s.progress.next_reflection)
          : '—'}
        <Extended> · {g.framework(s.framework_title)}</Extended>
      </div>
    </button>
  )
}

function NewGoalForm({ onDone, onCancel }: { onDone: (id: string) => void; onCancel: () => void }) {
  const [title, setTitle] = useState('')
  const [framework, setFramework] = useState('project_planning')
  const [target, setTarget] = useState('')
  const [metric, setMetric] = useState('')
  const [goalValue, setGoalValue] = useState('')
  const [unit, setUnit] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const submit = async (e: FormEvent) => {
    e.preventDefault()
    const goal: NewGoal = { title, framework }
    if (target.trim()) goal.target = target.trim()
    const n = Number(goalValue.replace(',', '.'))
    if (metric.trim() && goalValue.trim() && Number.isFinite(n))
      goal.key_results = [{ title: metric.trim(), target: n, unit: unit.trim() || undefined }]
    setBusy(true)
    try {
      const d = await invoke('goal_create', { goal })
      onDone(d.goal.id)
    } catch (x) {
      setError(commandError(x))
    } finally {
      setBusy(false)
    }
  }
  return (
    <form className="lh-card stack" aria-label={g.add} onSubmit={(e) => void submit(e)}>
      <label className="block">
        <span className="text-small text-fg-2">{g.addTitle}</span>
        <Input value={title} onChange={(e) => setTitle(e.target.value)} placeholder={g.addTitlePh} required />
      </label>
      <div className="grid gap-2 sm:grid-cols-2">
        <label className="block">
          <span className="text-small text-fg-2">{g.addFramework}</span>
          <NativeSelect className="w-full" value={framework} onChange={(e) => setFramework(e.target.value)}>
            {FRAMEWORKS.map(([id, name]) => (
              <option key={id} value={id}>
                {name}
              </option>
            ))}
          </NativeSelect>
        </label>
        <label className="block">
          <span className="text-small text-fg-2">{g.addTarget}</span>
          <Input value={target} onChange={(e) => setTarget(e.target.value)} placeholder={g.addTargetPh} />
        </label>
      </div>
      <div className="grid grid-cols-[1fr_96px_80px] gap-2">
        <label className="block">
          <span className="text-small text-fg-2">{g.addMetric}</span>
          <Input value={metric} onChange={(e) => setMetric(e.target.value)} placeholder={g.addMetricPh} />
        </label>
        <label className="block">
          <span className="text-small text-fg-2">{g.addTargetValue}</span>
          <Input value={goalValue} onChange={(e) => setGoalValue(e.target.value)} inputMode="decimal" placeholder="21" />
        </label>
        <label className="block">
          <span className="text-small text-fg-2">{g.addUnit}</span>
          <Input value={unit} onChange={(e) => setUnit(e.target.value)} placeholder="км" />
        </label>
      </div>
      {error && <ErrorLine text={error} />}
      <div className="btn-row">
        <Button type="submit" variant="primary" disabled={busy || !title.trim()}>
          {g.create}
        </Button>
        <Button variant="ghost" onClick={onCancel}>
          {g.cancel}
        </Button>
      </div>
    </form>
  )
}

/**
 * Goals (prototype goals.html): cards with progress, status against the plan, trend, next step
 * and next reflection; a goal without a next action is marked. Extended adds the key results
 * table. Everything numeric comes from the daemon (spec: goals, "Progress computed by code").
 */
export function GoalsPage() {
  const [adding, setAdding] = useState(false)
  const { data, error } = useLoad(() => invoke('goals_list', { status: 'all' }))
  const goals = data?.goals ?? []
  const active = goals.filter((s) => s.goal.status === 'active').length
  return (
    <Page
      title={g.title}
      wide
      lead={data ? g.lead(goals.length, active, goals.filter((x) => x.goal.status === 'paused').length) : undefined}
      actions={
        !adding && (
          <Button variant="primary" onClick={() => setAdding(true)}>
            {g.add}
          </Button>
        )
      }
    >
      {error && <ErrorLine text={error} />}
      {adding && (
        <NewGoalForm onCancel={() => setAdding(false)} onDone={(id) => navigate({ page: 'goal', goalId: id })} />
      )}
      {data && !goals.length && !adding && <Empty>{g.empty}</Empty>}
      {goals.length > 0 && (
        <div className="grid2" aria-label={g.title}>
          {goals.map((s) => (
            <GoalCard key={s.goal.id} s={s} />
          ))}
        </div>
      )}
      <Extended>
        {goals.some((s) => s.key_results.length) && (
          <section aria-label="Ключевые результаты" className="section">
            <div className="section-head">
              <h2 className="t-section">Ключевые результаты</h2>
            </div>
            <Table>
              <thead>
                <tr>
                  <Th>Цель</Th>
                  <Th>Результат</Th>
                  <Th num>Факт</Th>
                  <Th num>%</Th>
                  <Th>Тренд</Th>
                </tr>
              </thead>
              <tbody>
                {goals.flatMap((s) =>
                  s.key_results.map((k) => (
                    <tr key={k.id}>
                      <Td>{s.goal.title}</Td>
                      <Td>{k.title}</Td>
                      <Td num>{krValue(k)}</Td>
                      <Td num>{k.percent ?? '—'}</Td>
                      <Td>{g.trend(k.trend) ?? '—'}</Td>
                    </tr>
                  )),
                )}
              </tbody>
            </Table>
          </section>
        )}
      </Extended>
    </Page>
  )
}
