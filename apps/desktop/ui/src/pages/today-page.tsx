import { useState } from 'react'
import { useData } from '@/app/data'
import { Extended } from '@/app/mode'
import { ErrorLine, Section, useLoad } from '@/components/lh/page'
import { invoke, type TaskItem } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { reviewOn } from '@/lib/review'
import { localDate, reasonText, urgencyOf } from '@/lib/tasks'
import { t } from '@/strings'
import { RemindButton, RemindersSection } from './reminders'
import { BriefSection, CalendarSection, calendarView, useMeetingPeople, useTodayCalendar } from './today-calendar'
import { PrepCard } from './person-prep'
import type { PersonRef } from '@/lib/people'

/** How many ranked actions Today shows. */
const NOW_LIMIT = 5

/**
 * Today (prototype today.html): the date and a one-line summary, today's brief
 * (`GET /v1/briefs/today`), today's calendar (`GET /v1/calendar/events`), the daemon's "what now"
 * ranking (`GET /v1/now`) as checkable rows, stalled projects, waiting items and the Inbox.
 * The calendar and the brief load on their own: a failed read there never hides the actions.
 * The weekly goals of the prototype appear when the app gets their data.
 */
export function TodayPage() {
  const review = reviewOn(useData().settings)
  const { refreshInbox } = useData()
  const { data, error } = useLoad(async () => {
    const [inbox, now, waiting] = await Promise.all([
      invoke('inbox_list', { status: 'inbox' }),
      invoke('tasks_now', { limit: NOW_LIMIT }),
      invoke('tasks_list', { status: 'waiting' }),
    ])
    return { inbox, now, waiting }
  })
  const calendar = useTodayCalendar()
  const meetingPeople = useMeetingPeople(calendar.result)
  const [prep, setPrep] = useState<PersonRef | null>(null)
  // the brief is optional: none yet, or the module off, shows nothing
  const brief = useLoad(() => invoke('brief_today').catch(() => null))
  const { done, complete, error: doneError } = useComplete(() => void refreshInbox())

  const today = new Date()
  const dueToday = data?.now.actions.filter((a) => urgencyOf(a.reasons) !== null).length ?? 0

  return (
    <div className="screen center">
      <h1 className="t-display">{t.navToday}</h1>
      <div className="agent-line">
        <time dateTime={today.toISOString().slice(0, 10)}>{t.todayDate(today)}</time>
        {data && (
          <>
            <span aria-hidden>·</span>
            <span>{t.todaySummary(data.now.total, dueToday, data.inbox.length)}</span>
          </>
        )}
      </div>
      {(error || doneError) && <ErrorLine text={(error || doneError)!} />}
      {brief.data && <BriefSection brief={brief.data} />}
      {calendar.result && (
        <CalendarSection
          view={calendarView(calendar.result)}
          onRefresh={() => void calendar.refresh()}
          refreshing={calendar.refreshing}
          people={meetingPeople}
          onPrepare={setPrep}
        />
      )}
      {prep && <PrepCard key={prep.id} id={prep.id} name={prep.name} onClose={() => setPrep(null)} />}
      {data && (
        <>
          <Section
            title={t.todayNow}
            aside={
              <a className="link-btn" href="#/actions">
                {t.todayAllActions}
              </a>
            }
          >
            {!data.now.actions.length ? (
              <p className="m-0 text-fg-2">{t.todayNoNow}</p>
            ) : (
              <ol className="list" aria-label={t.todayNow}>
                {data.now.actions.map(({ item: i, project, reasons }) => (
                  <ActionRow
                    key={i.id}
                    item={i}
                    testId="now-item"
                    done={done.has(i.id)}
                    onDone={() => void complete(i.id)}
                    urgency={urgencyOf(reasons)}
                    project={project?.outcome}
                    why={reasons.length ? reasons.map(reasonText).join(', ') + (i.due?.text ? ` · «${i.due.text}»` : '') : null}
                  />
                ))}
              </ol>
            )}
            {data.now.total > data.now.actions.length && (
              <p className="mt-1 mb-0 text-small text-fg-2">{t.todayNowMore(data.now.total - data.now.actions.length)}</p>
            )}
          </Section>
          {data.now.stalled_projects.length > 0 && (
            <Section title={t.todayStalled} aside={t.todayStalledLead}>
              <ul className="list" aria-label={t.todayStalled}>
                {data.now.stalled_projects.map((p) => (
                  <li key={p.id} className="lh-row">
                    <span className="dot warn" aria-hidden />
                    <span className="title">{p.outcome}</span>
                  </li>
                ))}
              </ul>
            </Section>
          )}
          <RemindersSection />
          <Section title={t.todayWaiting}>
            {!data.waiting.length ? (
              <p className="m-0 text-fg-2">{t.todayNoWaiting}</p>
            ) : (
              <ul className="list" aria-label={t.todayWaiting}>
                {data.waiting.map((i) => (
                  <li key={i.id} className="lh-row">
                    <span className="dot warn" aria-hidden />
                    <span className="title">
                      {i.waiting_on ? <b className="font-medium">{i.waiting_on}</b> : null}
                      {i.waiting_on ? ' — ' : ''}
                      {i.title}
                      {i.due?.display && <span className="text-small text-fg-2"> · {t.dueLabel(i.due.display)}</span>}
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </Section>
          <section className="section">
            <a className="inbox-link" href="#/inbox">
              <span>
                <b className="font-medium">{t.todayInbox(data.inbox.length)}</b>
                {data.inbox.length > 0 && <span className="text-fg-2"> · {t.todayOldest(oldestDays(data.inbox))}</span>}
              </span>
              <span className="link-btn">{t.todayInboxOpen}</span>
            </a>
          </section>
          {review && (
            <section className="section" aria-label={t.weekReviewCard} data-testid="week-review-card">
              <a className="inbox-link" href="#/review">
                <span>
                  <b className="font-medium">{t.weekReviewCard}</b>
                  <span className="text-fg-2"> · {t.weekReviewLead}</span>
                </span>
                <span className="link-btn">{t.weekReviewOpen}</span>
              </a>
            </section>
          )}
        </>
      )}
    </div>
  )
}

/** Days since the oldest Inbox capture. */
export function oldestDays(items: { created_at: string }[]): number {
  const first = Math.min(...items.map((i) => Date.parse(i.created_at)).filter((x) => !Number.isNaN(x)))
  return Number.isFinite(first) ? Math.max(0, Math.floor((Date.now() - first) / 86_400_000)) : 0
}

/** Mark next actions done (`task_complete`); a failure unticks the row again. */
export function useComplete(after?: () => void) {
  const [done, setDone] = useState<ReadonlySet<string>>(new Set())
  const [error, setError] = useState<string | null>(null)
  const complete = async (id: string) => {
    if (done.has(id)) return
    setError(null)
    setDone((d) => new Set(d).add(id))
    try {
      await invoke('task_complete', { id })
      after?.()
    } catch (e) {
      setError(commandError(e))
      setDone((d) => {
        const n = new Set(d)
        n.delete(id)
        return n
      })
    }
  }
  return { done, complete, error }
}

/** One next action (prototype `.row`): a round check, the title, context, due and estimate. */
export function ActionRow({
  item: i,
  done,
  onDone,
  urgency,
  project,
  why,
  showContext = true,
  testId,
}: {
  item: TaskItem
  done: boolean
  onDone: () => void
  urgency?: 'overdue' | 'today' | null
  project?: string
  why?: string | null
  showContext?: boolean
  testId?: string
}) {
  // without the daemon's reasons (Actions), the due day alone says it
  if (urgency === undefined && i.due?.value) {
    const day = i.due.value.slice(0, 10)
    const today = localDate(new Date())
    urgency = day < today ? 'overdue' : day === today ? 'today' : null
  }
  return (
    <li className={done ? 'lh-row wrap done' : 'lh-row wrap'} data-testid={testId}>
      <input
        type="checkbox"
        className="lh-check"
        checked={done}
        disabled={done}
        onChange={onDone}
        aria-label={t.markDone(i.title)}
      />
      <span className="title">{i.title}</span>
      <span className="meta">
        {project && <span>{project}</span>}
        {showContext && i.contexts[0] && <span className="chip ctx">{i.contexts[0]}</span>}
        {urgency === 'overdue' && <span className="chip overdue">{`${t.overdue}: ${i.due?.display ?? i.due?.value}`}</span>}
        {urgency === 'today' && <span className="chip due">{t.dueTodayChip}</span>}
        {!urgency && i.due?.display && <span className="chip due">{t.dueLabel(i.due.display)}</span>}
        {i.estimate_min ? <span className="tabular">{t.minutes(i.estimate_min)}</span> : null}
      </span>
      {!done && <RemindButton title={i.title} />}
      {why && (
        <Extended>
          <span className="why">{t.todayWhy(why)}</span>
        </Extended>
      )}
    </li>
  )
}
