// Today's calendar and morning brief (redesign-desktop-shell "Today calendar", "Today brief"),
// against the fake app bridge: honest states, one-line locations, the collapsed long brief.
import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import type { CalendarEvent } from '@/lib/api'
import { renderApp } from '@/test-utils'
import { calendarView, eventTime, oneLine } from './today-calendar'

const p2 = (k: number) => String(k).padStart(2, '0')
const d = new Date()
const today = `${d.getFullYear()}-${p2(d.getMonth() + 1)}-${p2(d.getDate())}`
/** RFC 3339 for today at h:m in the machine's zone, with its offset (as the daemon writes). */
function at(h: number, m = 0, day = today) {
  const x = new Date(`${day}T${p2(h)}:${p2(m)}:00`)
  const off = -x.getTimezoneOffset()
  const sign = off >= 0 ? '+' : '-'
  return `${day}T${p2(h)}:${p2(m)}:00${sign}${p2(Math.floor(Math.abs(off) / 60))}:${p2(Math.abs(off) % 60)}`
}

const ev = (e: Partial<CalendarEvent>): CalendarEvent => ({
  calendar_id: 'c',
  account_id: 'a',
  calendar: 'Личный',
  uid: 'u',
  instance: 'i',
  title: 'x',
  start: at(10),
  end: at(11),
  all_day: false,
  status: 'confirmed',
  busy: true,
  recurring: false,
  ...e,
})

const BASE = { productivity: true }

describe('calendar view rules', () => {
  it('not connected, unreadable, stale without events, empty only after a good read', () => {
    expect(calendarView({ ok: { connected: false, events: null } }).kind).toBe('not_connected')
    expect(calendarView({ error: 'boom' })).toEqual({ kind: 'unreadable', detail: 'boom' })
    const events = { zone: 'Z', from: today, to: today, events: [], stale: true, issues: [{ account_id: 'a', code: 'permission_denied', message: 'no access' }] }
    expect(calendarView({ ok: { connected: true, events } })).toEqual({ kind: 'unreadable', detail: 'no access' })
    const v = calendarView({ ok: { connected: true, events: { ...events, stale: false, issues: [] } } })
    expect(v.kind === 'events' && v.events.length === 0 && !v.stale).toBe(true)
  })

  it('times: a range, across midnight, all day; locations on one line', () => {
    expect(eventTime(ev({}), today)).toBe('10:00–11:00')
    expect(eventTime(ev({ start: at(22), end: at(1, 0, '2999-01-01') }), today)).toBe('с 22:00')
    expect(eventTime(ev({ start: at(23, 0, '2000-01-01'), end: at(9, 30) }), today)).toBe('до 09:30')
    expect(eventTime(ev({ all_day: true, start: today, end: today }), today)).toBe('весь день')
    expect(oneLine('  Кафе «Хлеб и вино»\n  ул. Ленина, 5 \t')).toBe('Кафе «Хлеб и вино» ул. Ленина, 5')
  })
})

describe('today: calendar block', () => {
  it('not connected: one line with how to connect, never "no events"', async () => {
    renderApp(BASE, { hash: '#/today' })
    const cal = await screen.findByTestId('today-calendar')
    expect(within(cal).getByText(/Календарь не подключён/)).toBeInTheDocument()
    expect(within(cal).getByText('lh calendar connect eventkit')).toBeInTheDocument()
    expect(within(cal).queryByText('Событий нет')).toBeNull()
  })

  it('events with times and one-line locations, all-day first, a count', async () => {
    renderApp(
      {
        ...BASE,
        calendar: {
          events: [
            { title: 'Обед с Олегом', start: at(12), end: at(13), location: 'Кафе «Хлеб и вино»\nул. Ленина, 5' },
            { title: 'День рождения Ани', start: today, end: today, all_day: true },
            { title: 'Созвон', start: at(15), end: at(16), status: 'tentative' },
          ],
        },
      },
      { hash: '#/today' },
    )
    const cal = await screen.findByTestId('today-calendar')
    const rows = await within(cal).findAllByTestId('calendar-event')
    expect(rows.map((r) => r.textContent)).toEqual([
      'весь деньДень рождения Ани',
      '12:00–13:00Обед с Олегом · Кафе «Хлеб и вино» ул. Ленина, 5',
      '15:00–16:00Созвонпод вопросом',
    ])
    expect(within(cal).getByText('3 события')).toBeInTheDocument()
    expect(within(cal).queryByTestId('calendar-stale')).toBeNull()
  })

  it('stale with cached events: the events and a small note', async () => {
    renderApp(
      { ...BASE, calendar: { stale: true, issues: [{ account_id: 'acc-1', code: 'unavailable', message: 'server down' }], events: [{ title: 'Планёрка', start: at(9, 30), end: at(9, 45) }] } },
      { hash: '#/today' },
    )
    expect(await screen.findByTestId('calendar-stale')).toHaveTextContent('может быть устаревшим')
    expect(screen.getByText('Планёрка')).toBeInTheDocument()
  })

  it('a failed read says unread, not "no events"; the actions still show', async () => {
    renderApp({ ...BASE, calendar: { error: 'internal' }, tasks: [{ id: 'k1', title: 'Отправить отчёт' }] }, { hash: '#/today' })
    const cal = await screen.findByTestId('today-calendar')
    expect(within(cal).getByText(/Календарь не прочитан/)).toBeInTheDocument()
    expect(within(cal).queryByText('Событий нет')).toBeNull()
    expect(await screen.findByText('Отправить отчёт')).toBeInTheDocument()
  })

  it('a good empty read says no events', async () => {
    renderApp({ ...BASE, calendar: { events: [] } }, { hash: '#/today' })
    const cal = await screen.findByTestId('today-calendar')
    expect(within(cal).getByText('Событий нет')).toBeInTheDocument()
  })
})

describe('today: morning brief', () => {
  it('no brief yet: no block', async () => {
    renderApp(BASE, { hash: '#/today' })
    await screen.findByTestId('today-calendar')
    expect(screen.queryByTestId('today-brief')).toBeNull()
  })

  it('a long brief starts collapsed and opens', async () => {
    const text = 'Доброе утро. ' + 'Сегодня три встречи и два срока. '.repeat(12)
    renderApp({ ...BASE, brief: { text, created_at: `${today}T08:00:00` } }, { hash: '#/today' })
    const b = await screen.findByTestId('today-brief')
    expect(within(b).getByText('Утренняя сводка')).toBeInTheDocument()
    expect(within(b).getByText('в 08:00')).toBeInTheDocument()
    const more = within(b).getByRole('button', { name: 'Показать полностью' })
    expect(more).toHaveAttribute('aria-expanded', 'false')
    expect(b.querySelector('.brief-text')).toHaveClass('clamped')
    await userEvent.click(more)
    expect(within(b).getByRole('button', { name: 'Свернуть' })).toHaveAttribute('aria-expanded', 'true')
    expect(b.querySelector('.brief-text')).not.toHaveClass('clamped')
  })

  it('a short brief is shown whole, without a toggle', async () => {
    renderApp({ ...BASE, brief: { text: 'Спокойный день: одна встреча.', created_at: `${today}T08:00:00` } }, { hash: '#/today' })
    const b = await screen.findByTestId('today-brief')
    expect(within(b).getByText('Спокойный день: одна встреча.')).toBeInTheDocument()
    expect(within(b).queryByRole('button')).toBeNull()
  })
})
