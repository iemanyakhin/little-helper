import { useCallback, useEffect, useRef, useState } from 'react'
import { Extended } from '@/app/mode'
import { Section } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { invoke, type Brief, type CalendarEvent, type TodayCalendar } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { meetingKey, pe, PEOPLE_CHANGED_EVENT, type PersonRef } from '@/lib/people'
import { listen } from '@/lib/tauri'
import { t } from '@/strings'

/** App event: the daemon announced `calendar_changed` (payload: the changed days). */
export const CALENDAR_CHANGED_EVENT = 'calendar-changed'
/** A window focus reloads the calendar when the last load is older than this. */
export const FOCUS_RELOAD_MS = 60_000

export type CalendarResult = { ok: TodayCalendar } | { error: string }

/** One read of today's calendar; a failure is a result too (shown as unreadable). */
const fetchCalendar = (cmd: 'calendar_today' | 'calendar_sync'): Promise<CalendarResult> =>
  invoke(cmd).then(
    (ok) => ({ ok }),
    (e) => ({ error: commandError(e) }),
  )

/**
 * Today's calendar kept current (desktop-shell "Live Today calendar"): loaded on mount, again on
 * `calendar-changed`, on window focus after a minute, and by `refresh` (the daemon re-reads
 * the sources first: `calendar_sync`).
 */
export function useTodayCalendar() {
  const [result, setResult] = useState<CalendarResult | null>(null)
  const [refreshing, setRefreshing] = useState(false)
  const loadedAt = useRef(0)
  const show = useCallback((r: CalendarResult) => {
    loadedAt.current = Date.now()
    setResult(r)
  }, [])
  const load = useCallback((cmd: 'calendar_today' | 'calendar_sync') => fetchCalendar(cmd).then(show), [show])
  useEffect(() => {
    fetchCalendar('calendar_today').then(show)
    const off = listen(CALENDAR_CHANGED_EVENT, () => void load('calendar_today'))
    const onFocus = () => {
      if (Date.now() - loadedAt.current > FOCUS_RELOAD_MS) void load('calendar_today')
    }
    window.addEventListener('focus', onFocus)
    return () => {
      off()
      window.removeEventListener('focus', onFocus)
    }
  }, [load, show])
  const refresh = useCallback(async () => {
    setRefreshing(true)
    try {
      await load('calendar_sync')
    } finally {
      setRefreshing(false)
    }
  }, [load])
  return { result, refresh, refreshing }
}

/**
 * Known persons of today's meetings (change today-meeting-prep), keyed by [`meetingKey`];
 * reloaded with the calendar and on `people-changed`. An older service (no route) gives none.
 */
export function useMeetingPeople(calendarResult: CalendarResult | null) {
  const [people, setPeople] = useState<Map<string, PersonRef[]>>(new Map())
  const load = useCallback(
    () =>
      invoke('people_meetings', undefined).then(
        (d) => setPeople(new Map(d.meetings.map((m) => [meetingKey(m), m.people]))),
        () => setPeople(new Map()),
      ),
    [],
  )
  useEffect(() => {
    void load()
  }, [load, calendarResult])
  useEffect(() => listen(PEOPLE_CHANGED_EVENT, () => void load()), [load])
  return people
}

/** What the calendar block shows: one of the honest states of desktop-shell "Today calendar". */
export type CalendarView =
  | { kind: 'not_connected' }
  | { kind: 'unreadable'; detail: string | null }
  | { kind: 'events'; events: CalendarEvent[]; day: string; stale: boolean; detail: string | null }

/**
 * Classify a `calendar_today` answer (or its error). "No events" only when the read succeeded:
 * a stale read with nothing cached is unreadable, not an empty day.
 */
export function calendarView(r: { ok: TodayCalendar } | { error: string }): CalendarView {
  if ('error' in r) return { kind: 'unreadable', detail: r.error }
  if (!r.ok.connected || !r.ok.events) return { kind: 'not_connected' }
  const e = r.ok.events
  const detail = e.issues?.length ? e.issues.map((i) => i.message).join('; ') : null
  if (e.stale && !e.events.length) return { kind: 'unreadable', detail }
  const events = [...e.events].sort(
    (a, b) => Number(b.all_day) - Number(a.all_day) || Date.parse(startOf(a)) - Date.parse(startOf(b)),
  )
  return { kind: 'events', events, day: e.from.slice(0, 10), stale: e.stale, detail }
}

const startOf = (e: CalendarEvent) => (e.all_day ? `${e.start}T00:00:00` : e.start)

/** One line: whitespace and newlines collapsed. */
export const oneLine = (s: string | undefined) => (s ?? '').replace(/\s+/g, ' ').trim()

/** `HH:MM` as written by the daemon (its zone, not the machine's). */
const hm = (rfc3339: string) => rfc3339.slice(11, 16)

/** The time column: `09:30–09:45`, `до 10:00` / `с 22:00` across midnight, `весь день`. */
export function eventTime(e: CalendarEvent, day: string): string {
  if (e.all_day) return t.calAllDay
  const startsToday = e.start.slice(0, 10) === day
  const endsToday = e.end.slice(0, 10) === day
  if (startsToday && endsToday) return e.start === e.end ? hm(e.start) : `${hm(e.start)}–${hm(e.end)}`
  if (startsToday) return t.calFrom(hm(e.start))
  if (endsToday) return t.calUntil(hm(e.end))
  return t.calAllDay
}

export function CalendarSection({
  view,
  now = new Date(),
  onRefresh,
  refreshing = false,
  people,
  onPrepare,
}: {
  view: CalendarView
  now?: Date
  /** Known persons per event ([`meetingKey`]), for «Подготовиться» (change today-meeting-prep). */
  people?: Map<string, PersonRef[]>
  onPrepare?: (p: PersonRef) => void
  /** «Обновить»: shown when an account is connected. */
  onRefresh?: () => void
  refreshing?: boolean
}) {
  const count = view.kind === 'events' && view.events.length ? t.calCount(view.events.length) : undefined
  const button = onRefresh && view.kind !== 'not_connected' && (
    <button
      type="button"
      className="link-btn"
      onClick={onRefresh}
      disabled={refreshing}
      aria-label={t.calRefreshLabel}
      data-testid="calendar-refresh"
    >
      {refreshing ? t.calRefreshing : t.calRefresh}
    </button>
  )
  const aside =
    count || button ? (
      <>
        {count}
        {count && button && <span aria-hidden> · </span>}
        {button}
      </>
    ) : undefined
  return (
    <Section title={t.calTitle} aside={aside} data-testid="today-calendar">
      {view.kind === 'not_connected' && (
        <p className="m-0 text-fg-2">
          {t.calNotConnected} <code className="font-mono text-small">lh calendar connect eventkit</code>
        </p>
      )}
      {view.kind === 'unreadable' && (
        <>
          <p className="m-0 text-fg-2" role="status">
            {t.calUnreadable}
          </p>
          {view.detail && (
            <Extended>
              <p className="mt-1 mb-0 text-small text-fg-2">{view.detail}</p>
            </Extended>
          )}
        </>
      )}
      {view.kind === 'events' && (
        <>
          {!view.events.length ? (
            <p className="m-0 text-fg-2">{t.calEmpty}</p>
          ) : (
            <EventList events={view.events} day={view.day} now={now} people={people} onPrepare={onPrepare} />
          )}
          {view.stale && (
            <p className="mt-2 mb-0 text-small text-fg-2" data-testid="calendar-stale">
              {t.calStale}
              {view.detail && (
                <Extended>
                  <span> · {view.detail}</span>
                </Extended>
              )}
            </p>
          )}
        </>
      )}
    </Section>
  )
}

function EventList({
  events,
  day,
  now,
  people,
  onPrepare,
}: {
  events: CalendarEvent[]
  day: string
  now: Date
  people?: Map<string, PersonRef[]>
  onPrepare?: (p: PersonRef) => void
}) {
  const at = now.getTime()
  // the now line goes before the first timed event that has not started, between two events
  const next = events.findIndex((e) => !e.all_day && Date.parse(e.start) > at)
  const showNow = next > 0 && events.slice(0, next).some((e) => !e.all_day)
  const nowText = now.toLocaleTimeString('ru-RU', { hour: '2-digit', minute: '2-digit' })
  return (
    <ul className="events" aria-label={t.calTitle}>
      {events.map((e, i) => {
        const past = !e.all_day && Date.parse(e.end) <= at
        const cancelled = e.status === 'cancelled'
        const where = oneLine(e.location)
        return (
          <li key={`${e.uid}/${e.instance}`} className="contents">
            {showNow && i === next && (
              <div className="now-line" aria-label={t.calNow(nowText)}>
                {t.calNow(nowText)}
              </div>
            )}
            <div className={past || cancelled ? 'event past' : 'event'} data-testid="calendar-event">
              <time dateTime={e.start}>{eventTime(e, day)}</time>
              <span className={cancelled ? 'line-through' : undefined}>
                {oneLine(e.title) || t.calNoTitle}
                {where && <span className="text-small text-fg-2"> · {where}</span>}
              </span>
              {cancelled ? (
                <Badge>{t.calCancelled}</Badge>
              ) : e.status === 'tentative' ? (
                <Badge variant="info">{t.calTentative}</Badge>
              ) : (
                <span />
              )}
            </div>
            {!past && !cancelled && onPrepare && (people?.get(meetingKey(e))?.length ?? 0) > 0 && (
              <div className="event-prep flex flex-wrap gap-1" data-testid="meeting-prep">
                {people!.get(meetingKey(e))!.map((p, _, all) => (
                  <Button key={p.id} size="sm" variant="ghost" aria-label={pe.prepWith(p.name)} onClick={() => onPrepare(p)}>
                    {all.length > 1 ? `${pe.prepShort}: ${p.name}` : pe.prepShort}
                  </Button>
                ))}
              </div>
            )}
          </li>
        )
      })}
    </ul>
  )
}

/** Longer briefs start collapsed to their first lines. */
const LONG_BRIEF = 280

export function BriefSection({ brief }: { brief: Brief }) {
  const text = brief.text.trim()
  const long = text.length > LONG_BRIEF || text.split('\n').length > 4
  const [open, setOpen] = useState(false)
  const at = new Date(brief.created_at)
  const time = Number.isNaN(at.getTime()) ? '' : at.toLocaleTimeString('ru-RU', { hour: '2-digit', minute: '2-digit' })
  return (
    <Section title={t.briefTitle} aside={time ? t.briefAt(time) : undefined} data-testid="today-brief">
      <p className={long && !open ? 'brief-text clamped' : 'brief-text'} id="today-brief-text">
        {text}
      </p>
      {long && (
        <button
          type="button"
          className="link-btn text-small"
          aria-expanded={open}
          aria-controls="today-brief-text"
          onClick={() => setOpen((o) => !o)}
        >
          {open ? t.briefLess : t.briefMore}
        </button>
      )}
      <Extended>
        <p className="mt-1 mb-0 text-small text-fg-2">
          {[brief.trigger === 'scheduled' ? t.briefScheduled : t.briefManual, brief.source === 'model' ? brief.model : t.briefTemplate]
            .filter(Boolean)
            .join(' · ')}
        </p>
      </Extended>
    </Section>
  )
}
