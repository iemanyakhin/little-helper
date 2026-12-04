import { useState } from 'react'
import { ErrorLine, useLoad } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { toast } from '@/components/ui/toast'
import { invoke } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { shortDay } from '@/lib/goals'
import { FlowsPanel } from '@/components/lh/sankey'
import { dayMonth, pendingIn, rv, startedEarlier, type Review, type ReviewEntry, type ReviewProposal } from '@/lib/review'

/**
 * Weekly review (add-tasks-weekly-review 4.1): the intro, then the steps one at a time with
 * progress; each entry shows the proposals computed by code with «Принять» / «Пропустить»
 * (`next_action` asks for a title, `defer` shows its date with a date picker); «Шаг пройден»,
 * «Завершить обзор». Every change goes through `/v1/reviews*` and is applied only on accept.
 * An open review prepared on an earlier day asks first: continue it or start over.
 */
export function ReviewPage() {
  const { data, setData, error } = useLoad(() => invoke('review_current'))
  const [busy, setBusy] = useState(false)
  const [startError, setStartError] = useState<string | null>(null)
  // an open review from an earlier day: offer to continue it or start over (#26)
  const [kept, setKept] = useState<string | null>(null)
  const d = new Date()
  const today = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
  const askContinue = data && startedEarlier(data, today) && kept !== data.id

  const start = async (fresh: boolean) => {
    setBusy(true)
    setStartError(null)
    try {
      setData(await invoke('review_start', { fresh }))
    } catch (e) {
      setStartError(commandError(e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="screen center">
      <div className="screen-head">
        <div className="min-w-0">
          <h1 className="t-title">{rv.title}</h1>
          <p className="lead">{rv.lead}</p>
        </div>
        {data && data.status === 'open' && (
          <div className="btn-row">
            <Button variant="ghost" size="sm" onClick={() => void start(true)} disabled={busy}>
              {rv.restart}
            </Button>
          </div>
        )}
      </div>
      {error && <ErrorLine text={error} />}
      {startError && <ErrorLine text={startError} />}
      {data === null && !error && (
        <div className="stack">
          <p className="m-0 text-fg-2">{rv.noneOpen}</p>
          <div className="btn-row">
            <Button variant="primary" onClick={() => void start(false)} disabled={busy}>
              {busy ? rv.starting : rv.start}
            </Button>
          </div>
        </div>
      )}
      {data && askContinue && (
        <div className="callout stack mb-4" data-testid="review-continued">
          <p className="m-0">{rv.continued(dayMonth(data.as_of))}</p>
          <div className="btn-row">
            <Button variant="primary" onClick={() => setKept(data.id)} disabled={busy}>
              {rv.keep}
            </Button>
            <Button onClick={() => void start(true)} disabled={busy}>
              {rv.restart}
            </Button>
          </div>
        </div>
      )}
      {data && data.status === 'open' && <Wizard review={data} onChange={setData} />}
      {data && data.status !== 'open' && <Finished review={data} onStart={() => void start(false)} />}
      <FlowsPanel initialPeriod="week" />
    </div>
  )
}

function Finished({ review, onStart }: { review: Review; onStart: () => void }) {
  return (
    <div className="lh-card stack" data-testid="review-done">
      <b className="font-medium">{rv.finished}</b>
      <p className="m-0 text-fg-2">{rv.outcome(review.outcome)}</p>
      <div className="btn-row">
        <Button onClick={onStart}>{rv.start}</Button>
      </div>
    </div>
  )
}

function Wizard({ review, onChange }: { review: Review; onChange: (r: Review) => void }) {
  const steps = review.steps
  const firstOpen = Math.max(0, steps.findIndex((s) => !s.done))
  const [index, setIndex] = useState(firstOpen)
  const [error, setError] = useState<string | null>(null)
  const i = Math.min(index, steps.length - 1)
  const step = steps[i]
  const last = i === steps.length - 1

  const run = async (f: () => Promise<Review>) => {
    setError(null)
    try {
      const r = await f()
      onChange(r)
      return r
    } catch (e) {
      setError(commandError(e))
      return null
    }
  }
  const stepDone = async () => {
    const r = step.done ? review : await run(() => invoke('review_step_done', { id: review.id, step: step.id }))
    if (r && !last) setIndex(i + 1)
  }
  const finish = async () => {
    const r = await run(() => invoke('review_complete', { id: review.id }))
    if (r) toast({ title: rv.finished, description: rv.outcome(r.outcome), variant: 'success' })
  }

  return (
    <>
      <p className="callout m-0 mb-4 whitespace-pre-line" data-testid="review-intro">
        {review.intro}
      </p>
      <nav aria-label={rv.steps}>
        <ol className="review-steps">
          {steps.map((s, k) => (
            <li key={s.id}>
              <button
                type="button"
                aria-current={k === i ? 'step' : undefined}
                className={s.done ? 'done' : undefined}
                onClick={() => setIndex(k)}
              >
                {s.done && <span aria-hidden>✓</span>}
                {s.title}
                {s.done && <span className="sr-only"> ({rv.stepDoneMark})</span>}
              </button>
            </li>
          ))}
        </ol>
      </nav>
      <section aria-label={step.title} data-testid="review-step">
        <div className="section-head">
          <h2 className="t-section">{step.title}</h2>
          <span className="text-small text-fg-2">
            {rv.stepOf(i + 1, steps.length)} · {rv.pending(pendingIn(step))}
          </span>
        </div>
        <p className="m-0 font-medium">{step.question}</p>
        {step.note && <p className="mt-1 mb-0 text-small text-fg-2">{step.note}</p>}
        <div className="mt-2">
          {!step.entries.length && <p className="m-0 py-2 text-fg-2">{rv.empty}</p>}
          {step.entries.map((e) => (
            <Entry key={`${e.kind}-${e.id}`} reviewId={review.id} entry={e} onChange={onChange} onError={setError} />
          ))}
        </div>
      </section>
      {error && <ErrorLine text={error} />}
      <div className="btn-row mt-4">
        <Button variant="ghost" onClick={() => setIndex(i - 1)} disabled={i === 0}>
          {rv.prev}
        </Button>
        {!last && (
          <Button variant={step.done ? 'secondary' : 'primary'} onClick={() => void stepDone()}>
            {step.done ? rv.next : rv.stepDone}
          </Button>
        )}
        {last && !step.done && <Button onClick={() => void stepDone()}>{rv.stepDone}</Button>}
        {last && (
          <Button variant="primary" onClick={() => void finish()}>
            {rv.finish}
          </Button>
        )}
      </div>
    </>
  )
}

/**
 * One entry with its proposals: they are alternatives (accepting one skips the others in the
 * daemon), so each is a button; «Пропустить» skips them all.
 */
function Entry({
  reviewId,
  entry: e,
  onChange,
  onError,
}: {
  reviewId: string
  entry: ReviewEntry
  onChange: (r: Review) => void
  onError: (m: string | null) => void
}) {
  const proposals = e.proposals ?? []
  const pending = proposals.filter((p) => p.status === 'pending')
  const decided = proposals.filter((p) => p.status === 'accepted' || p.status === 'failed')
  const defer = pending.find((p) => p.kind === 'defer')
  const needsTitle = pending.find((p) => p.needs_title)
  const [title, setTitle] = useState('')
  const [date, setDate] = useState(defer?.date ?? '')

  const accept = async (p: ReviewProposal) => {
    onError(null)
    try {
      onChange(
        await invoke('review_accept', {
          id: reviewId,
          proposal: p.id,
          title: p.needs_title ? title : null,
          date: p.kind === 'defer' && date && date !== p.date ? date : null,
        }),
      )
    } catch (x) {
      onError(commandError(x))
    }
  }
  const skipAll = async () => {
    onError(null)
    try {
      let r: Review | null = null
      for (const p of pending) r = await invoke('review_skip', { id: reviewId, proposal: p.id })
      if (r) onChange(r)
    } catch (x) {
      onError(commandError(x))
    }
  }

  return (
    <div className="review-entry" role="group" aria-label={e.title} data-testid="review-entry">
      <div>
        <span>{e.title}</span>
        {e.detail && <div className="detail">{e.detail}</div>}
      </div>
      {pending.length > 0 && (
        <div className="review-proposal">
          {needsTitle && (
            <Input
              className="w-64"
              aria-label={`${rv.titleLabel}: ${e.title}`}
              placeholder={rv.titlePh}
              value={title}
              onChange={(x) => setTitle(x.target.value)}
              onKeyDown={(x) => x.key === 'Enter' && title.trim() && void accept(needsTitle)}
            />
          )}
          {pending.map((p) => (
            <Button
              key={p.id}
              size="sm"
              variant={p.kind === 'complete' ? 'primary' : 'secondary'}
              disabled={p.needs_title && !title.trim()}
              onClick={() => void accept(p)}
            >
              {p.kind === 'defer' && date && date !== p.date ? rv.deferTo(shortDay(date)) : p.label}
            </Button>
          ))}
          {defer && (
            <Input
              type="date"
              className="w-40"
              aria-label={`${rv.dateLabel}: ${e.title}`}
              value={date}
              onChange={(x) => setDate(x.target.value)}
            />
          )}
          <Button size="sm" variant="ghost" onClick={() => void skipAll()}>
            {rv.skip}
          </Button>
        </div>
      )}
      {pending.length === 0 && proposals.length > 0 && (
        <div className="review-proposal text-small text-fg-2" data-testid="proposal-status">
          {decided.length ? (
            decided.map((p) => (
              <span key={p.id} className="inline-flex items-center gap-2">
                <Badge variant={p.status === 'accepted' ? 'success' : 'warning'}>{rv.status(p.status)}</Badge>
                <span>{p.kind === 'defer' && p.date ? rv.deferTo(shortDay(p.date)) : p.label}</span>
                {p.error && <span className="text-danger-fg">{p.error}</span>}
              </span>
            ))
          ) : (
            <Badge variant="neutral">{rv.status('skipped')}</Badge>
          )}
        </div>
      )}
    </div>
  )
}
