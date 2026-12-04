import { useMemo, useRef, useState, type KeyboardEvent, type PointerEvent as RPointerEvent } from 'react'
import { useMode } from '@/app/mode'
import { ErrorLine, Section, Table, Td, Th, useLoad } from '@/components/lh/page'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { toast } from '@/components/ui/toast'
import { invoke } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import {
  DAY_PX,
  addDays,
  dayLabel,
  daysBetween,
  dragChange,
  pl,
  toMs,
  type PlanBar,
  type PlanChanged,
  type PlanMilestone,
  type PlanScope,
  type PlanView,
  type Zoom,
} from '@/lib/plan'
import { cn } from '@/lib/utils'

/** «Сделано · Отменить» stays this long. */
const UNDO_MS = 8_000
const ROW = 32
const HEAD = 40
const LABEL_W = 220

type Row =
  | { kind: 'section'; title: string }
  | { kind: 'bar'; bar: PlanBar }
  | { kind: 'milestones'; title: string; items: PlanMilestone[] }

function rowsOf(v: PlanView): Row[] {
  const rows: Row[] = []
  let section: string | null = null
  for (const b of v.bars) {
    if (b.section !== section) {
      section = b.section
      rows.push({ kind: 'section', title: b.section })
    }
    rows.push({ kind: 'bar', bar: b })
  }
  const groups: [string, string[]][] = [
    [pl.milestones, ['milestone']],
    [pl.milestoneKind('key_result'), ['key_result', 'goal_target']],
    [pl.milestoneKind('meeting'), ['meeting']],
  ]
  for (const [title, kinds] of groups) {
    const items = v.milestones.filter((m) => kinds.includes(m.kind))
    if (items.length) rows.push({ kind: 'milestones', title, items })
  }
  return rows
}

/**
 * A linear time scale (what `d3-scale`'s `scaleUtc` does here): `d3-scale` pulls in
 * `d3-color`, which assigns `toString` on prototype objects at load and throws under Tauri's
 * frozen `Object.prototype` (the same reason Mermaid runs in a frame, add-chat-diagrams).
 */
function timeScale(d0: number, d1: number, width: number) {
  const k = width / (d1 - d0)
  return (t: number) => (t - d0) * k
}

/** A label that fits the label column. */
function short(s: string, max = 30): string {
  return s.length > max ? `${s.slice(0, max - 1).trimEnd()}…` : s
}

/** Ticks of the time axis: every day (week zoom), every week start (month) or month start (quarter). */
function ticks(from: string, to: string, zoom: Zoom): string[] {
  const out: string[] = []
  for (let d = from; d <= to; d = addDays(d, 1)) {
    const wd = new Date(toMs(d)).getUTCDay()
    if (zoom === 'week' || (zoom === 'month' && wd === 1) || (zoom === 'quarter' && d.endsWith('-01'))) out.push(d)
  }
  return out
}

/**
 * The «План» tab of a project or a goal (spec: plan-gantt): bars, milestones, key results and
 * meetings on a time axis with today's line, weekly overload and dependency arrows; dragging a
 * bar moves its start and due date, dragging its right edge only the due date; the same with
 * ← → and Shift + ← → on a focused bar; each change shows «Сделано · Отменить». The table view
 * edits the same dates in date fields.
 */
export function PlanPanel({ scope, id }: { scope: PlanScope; id: string }) {
  const { data: v, setData, error, reload } = useLoad(() => invoke('plan_get', { scope, id }), `${scope}:${id}`)
  const [zoom, setZoom] = useState<Zoom>('month')
  const [view, setView] = useState<'chart' | 'table'>('chart')
  const [showCritical, setShowCritical] = useState(false)
  const [actionError, setActionError] = useState<string | null>(null)
  const [mode] = useMode()

  const refresh = async () => setData(await invoke('plan_get', { scope, id }))
  const done = (r: PlanChanged) => {
    if (!r.undo_id) return
    const undoId = r.undo_id
    toast({
      title: pl.doneTitle(r.summary),
      description: r.warnings?.length ? r.warnings.map(pl.warning).join('. ') : undefined,
      variant: 'success',
      duration: UNDO_MS,
      action: {
        label: pl.undo,
        onClick: () =>
          void invoke('undo_action', { id: undoId }).then(
            () => {
              toast({ title: pl.undone })
              void refresh()
            },
            (e) => toast({ title: commandError(e), variant: 'danger' }),
          ),
      },
    })
  }
  const act = async (f: () => Promise<unknown>) => {
    setActionError(null)
    try {
      const r = await f()
      if (r && typeof r === 'object' && 'summary' in r) done(r as PlanChanged)
      await refresh()
    } catch (e) {
      const err = e as { code?: string }
      setActionError(err.code === 'dependency_cycle' ? pl.cycle : commandError(e))
    }
  }
  const moveBar = (b: PlanBar, how: 'move' | 'resize', days: number) => {
    const change = dragChange(b, how, days)
    if (change) void act(() => invoke('plan_task_change', { id: b.id, change }))
  }
  const moveMilestone = (m: PlanMilestone, days: number) => {
    if (!days || !m.editable) return
    const date = addDays(m.date, days)
    if (m.kind === 'key_result') void act(() => invoke('plan_kr_date', { id: m.id, dueDate: date }))
    else void act(() => invoke('plan_milestone_change', { id: m.id, patch: { date } }))
  }

  if (!v) return error ? <ErrorLine text={error} /> : <p className="text-fg-2">…</p>
  const extended = mode === 'extended'
  const nothing = !v.bars.length && !v.milestones.length
  return (
    <div className="plan stack" data-testid="plan">
      <div className="plan-toolbar">
        <div role="group" aria-label={pl.zoom} className="seg">
          {(['week', 'month', 'quarter'] as Zoom[]).map((z) => (
            <Button key={z} size="sm" variant={zoom === z ? 'primary' : 'ghost'} aria-pressed={zoom === z} onClick={() => setZoom(z)}>
              {z === 'week' ? pl.zoomWeek : z === 'month' ? pl.zoomMonth : pl.zoomQuarter}
            </Button>
          ))}
        </div>
        <div role="group" aria-label={pl.view} className="seg">
          <Button size="sm" variant={view === 'chart' ? 'primary' : 'ghost'} aria-pressed={view === 'chart'} onClick={() => setView('chart')}>
            {pl.viewChart}
          </Button>
          <Button size="sm" variant={view === 'table' ? 'primary' : 'ghost'} aria-pressed={view === 'table'} onClick={() => setView('table')}>
            {pl.viewTable}
          </Button>
        </div>
        {extended && v.critical.length > 0 && (
          <label className="flex items-center gap-1.5 text-small" title={pl.criticalHint}>
            <input type="checkbox" className="lh-check" checked={showCritical} onChange={(e) => setShowCritical(e.target.checked)} />
            {pl.critical}
          </label>
        )}
      </div>
      {v.calendar_stale && <p className="callout warn m-0 text-small">{pl.stale}</p>}
      {actionError && <ErrorLine text={actionError} />}
      {nothing ? (
        <p className="m-0 text-fg-2">{pl.empty}</p>
      ) : view === 'chart' ? (
        <GanttChart v={v} zoom={zoom} critical={extended && showCritical} onBar={moveBar} onMilestone={moveMilestone} />
      ) : (
        <PlanTable v={v} act={act} />
      )}
      <WeekLoads v={v} />
      <Links v={v} act={act} />
      <AddMilestone v={v} act={act} onAdded={reload} />
    </div>
  )
}

type Drag = { id: string; how: 'move' | 'resize' | 'milestone'; x0: number; days: number }

function GanttChart({
  v,
  zoom,
  critical,
  onBar,
  onMilestone,
}: {
  v: PlanView
  zoom: Zoom
  critical: boolean
  onBar: (b: PlanBar, how: 'move' | 'resize', days: number) => void
  onMilestone: (m: PlanMilestone, days: number) => void
}) {
  const px = DAY_PX[zoom]
  const from = addDays(v.from, -1)
  const to = addDays(v.to, 2)
  const width = (daysBetween(from, to) + 1) * px
  const x = useMemo(() => timeScale(toMs(from), toMs(to) + 86_400_000, width + px), [from, to, width, px])
  const xd = (d: string) => x(toMs(d))
  const rows = rowsOf(v)
  const height = HEAD + rows.length * ROW + 8
  const [drag, setDrag] = useState<Drag | null>(null)
  const dragRef = useRef<Drag | null>(null)
  const rowY = new Map<string, number>()
  rows.forEach((r, i) => {
    if (r.kind === 'bar') rowY.set(r.bar.id, HEAD + i * ROW + ROW / 2)
  })
  const barOf = new Map(v.bars.map((b) => [b.id, b]))

  const start = (e: RPointerEvent<SVGElement>, id: string, how: Drag['how']) => {
    e.stopPropagation()
    ;(e.currentTarget as Element).setPointerCapture?.(e.pointerId)
    const d = { id, how, x0: e.clientX, days: 0 }
    dragRef.current = d
    setDrag(d)
  }
  const moveP = (e: RPointerEvent<SVGElement>) => {
    const d = dragRef.current
    if (!d) return
    const days = Math.round((e.clientX - d.x0) / px)
    if (days !== d.days) {
      const nd = { ...d, days }
      dragRef.current = nd
      setDrag(nd)
    }
  }
  const end = () => {
    const d = dragRef.current
    dragRef.current = null
    setDrag(null)
    if (!d || !d.days) return
    if (d.how === 'milestone') {
      const m = v.milestones.find((x) => x.id === d.id)
      if (m) onMilestone(m, d.days)
    } else {
      const b = barOf.get(d.id)
      if (b) onBar(b, d.how, d.days)
    }
  }
  const keyBar = (e: KeyboardEvent, b: PlanBar) => {
    if (!b.editable) return
    const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0
    if (!step) return
    e.preventDefault()
    onBar(b, e.shiftKey ? 'resize' : 'move', step)
  }
  const keyMilestone = (e: KeyboardEvent, m: PlanMilestone) => {
    const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0
    if (!step || !m.editable) return
    e.preventDefault()
    onMilestone(m, step)
  }

  const shown = (b: PlanBar) => {
    if (!drag || drag.id !== b.id) return { s: b.start, e: b.end }
    if (drag.how === 'move') return { s: addDays(b.start, drag.days), e: addDays(b.end, drag.days) }
    const e = addDays(b.end, drag.days)
    return { s: b.start, e: e < b.start ? b.start : e }
  }
  const today = xd(v.today)

  return (
    <div className="gantt" role="group" aria-label={pl.chartLabel(v.title)}>
      <svg width={LABEL_W} height={height} className="gantt-labels" aria-hidden>
        {rows.map((r, i) => {
          const text = r.kind === 'bar' ? r.bar.title : r.title
          return (
            <g key={i}>
              {r.kind === 'section' && <rect x={0} y={HEAD + i * ROW} width={LABEL_W} height={ROW} className="gantt-section" />}
              <text x={12} y={HEAD + i * ROW + ROW / 2} dy="0.35em" className={cn('gantt-label', r.kind !== 'bar' && 'section')}>
                {short(text)}
              </text>
            </g>
          )
        })}
      </svg>
      <div className="gantt-scroll">
        <svg
          width={width}
          height={height}
          className="gantt-svg"
          onPointerMove={moveP}
          onPointerUp={end}
          onPointerCancel={end}
          role="presentation"
        >
          <defs>
            <marker id="gantt-arrow" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
              <path d="M0,0 L8,4 L0,8 z" className="gantt-arrowhead" />
            </marker>
            <pattern id="gantt-lag" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
              <rect width="3" height="6" className="gantt-lag-stripe" />
            </pattern>
          </defs>
          {/* weeks over the capacity */}
          {v.weeks
            .filter((w) => w.over)
            .map((w) => (
              <g key={w.start}>
                <rect x={xd(w.start)} y={0} width={7 * px} height={height} className="gantt-over" />
                <rect x={xd(w.start)} y={HEAD - 6} width={7 * px} height={4} className="gantt-over-mark">
                  <title>{pl.overload(w)}</title>
                </rect>
              </g>
            ))}
          {ticks(from, to, zoom).map((d) => (
            <g key={d}>
              <line x1={xd(d)} x2={xd(d)} y1={HEAD - 4} y2={height} className="gantt-grid" />
              <text x={xd(d) + 3} y={HEAD - 14} className="gantt-tick">
                {zoom === 'week' ? Number(d.slice(8, 10)) : dayLabel(d)}
              </text>
            </g>
          ))}
          {rows.map((r, i) =>
            r.kind === 'section' ? <rect key={`s${i}`} x={0} y={HEAD + i * ROW} width={width} height={ROW} className="gantt-section" /> : null,
          )}
          {/* dependency arrows */}
          {v.links.map((l) => {
            const a = barOf.get(l.from)
            const b = barOf.get(l.to)
            const ya = rowY.get(l.from)
            const yb = rowY.get(l.to)
            if (!a || !b || ya == null || yb == null) return null
            const x1 = xd(addDays(shown(a).e, 1))
            const x2 = xd(shown(b).s)
            const mid = Math.max(x1 + 8, Math.min(x2 - 8, x1 + 12))
            return (
              <path
                key={`${l.from}-${l.to}`}
                d={`M${x1},${ya} H${mid} V${yb} H${x2 - 1}`}
                className={cn('gantt-link', l.status === 'proposed' && 'proposed', critical && v.critical.includes(l.from) && v.critical.includes(l.to) && 'crit')}
                markerEnd="url(#gantt-arrow)"
                data-testid={`link-${l.status}`}
              />
            )
          })}
          {rows.map((r, i) => {
            const y = HEAD + i * ROW
            if (r.kind === 'bar') {
              const b = r.bar
              const { s, e } = shown(b)
              const bx = xd(s)
              const bw = Math.max(px, xd(addDays(e, 1)) - bx)
              const lagFrom = b.due && b.due < e ? xd(addDays(b.due, 1)) : null
              return (
                <g
                  key={b.id}
                  role="button"
                  tabIndex={0}
                  aria-label={pl.barLabel(b)}
                  aria-describedby={b.editable ? 'gantt-keys' : undefined}
                  className={cn('gantt-bar', b.status, b.blocked && 'blocked', critical && b.critical && 'crit', b.editable && 'editable', drag?.id === b.id && 'dragging')}
                  onKeyDown={(ev) => keyBar(ev, b)}
                  data-testid="gantt-bar"
                  data-id={b.id}
                >
                  <rect
                    x={bx}
                    y={y + 7}
                    width={bw}
                    height={ROW - 14}
                    rx={4}
                    className="gantt-bar-body"
                    onPointerDown={b.editable ? (ev) => start(ev, b.id, 'move') : undefined}
                  />
                  {lagFrom != null && lagFrom < bx + bw && (
                    <rect x={lagFrom} y={y + 7} width={bx + bw - lagFrom} height={ROW - 14} rx={4} fill="url(#gantt-lag)" className="gantt-lag" pointerEvents="none" />
                  )}
                  {b.editable && (
                    <rect
                      x={bx + bw - 6}
                      y={y + 7}
                      width={8}
                      height={ROW - 14}
                      className="gantt-handle"
                      onPointerDown={(ev) => start(ev, b.id, 'resize')}
                      data-testid="gantt-handle"
                    />
                  )}
                  {b.lag_days > 0 && (
                    <text x={bx + bw + 4} y={y + ROW / 2 + 4} className="gantt-lag-text">
                      {pl.lag(b.lag_days)}
                    </text>
                  )}
                  <title>{[pl.barLabel(b), ...(b.warnings ?? []).map(pl.warning)].join('\n')}</title>
                </g>
              )
            }
            if (r.kind === 'milestones') {
              return (
                <g key={`m${i}`}>
                  {r.items.map((m) => {
                    const days = drag?.id === m.id ? drag.days : 0
                    const cx = xd(addDays(m.date, days)) + px / 2
                    const cy = y + ROW / 2
                    const s = 7
                    return (
                      <g
                        key={m.id}
                        role={m.editable ? 'button' : 'img'}
                        tabIndex={m.editable ? 0 : -1}
                        aria-label={pl.milestoneLabel(m)}
                        className={cn('gantt-ms', m.kind, m.done && 'done', m.editable && 'editable')}
                        onKeyDown={(ev) => keyMilestone(ev, m)}
                        onPointerDown={m.editable ? (ev) => start(ev, m.id, 'milestone') : undefined}
                        data-testid="gantt-milestone"
                      >
                        {m.kind === 'meeting' ? (
                          <circle cx={cx} cy={cy} r={5} />
                        ) : (
                          <path d={`M${cx},${cy - s} L${cx + s},${cy} L${cx},${cy + s} L${cx - s},${cy} z`} />
                        )}
                        <title>{pl.milestoneLabel(m)}</title>
                      </g>
                    )
                  })}
                </g>
              )
            }
            return null
          })}
          <line x1={today} x2={today} y1={HEAD - 8} y2={height} className="gantt-today" />
          <text x={today + 3} y={HEAD - 26} className="gantt-today-text">
            {pl.today}
          </text>
        </svg>
      </div>
      <p id="gantt-keys" className="sr-only">
        {pl.keysHint}
      </p>
    </div>
  )
}

function PlanTable({ v, act }: { v: PlanView; act: (f: () => Promise<unknown>) => Promise<void> }) {
  const title = new Map(v.bars.map((b) => [b.id, b.title]))
  return (
    <div className="stack">
      <Table aria-label={pl.chartLabel(v.title)}>
        <thead>
          <tr>
            <Th>{pl.colTask}</Th>
            <Th>{pl.colStart}</Th>
            <Th>{pl.colEnd}</Th>
            <Th>{pl.colDue}</Th>
            <Th>{pl.colStatus}</Th>
            <Th num>{pl.colLag}</Th>
            <Th>{pl.colWaits}</Th>
          </tr>
        </thead>
        <tbody>
          {v.bars.map((b) => (
            <tr key={b.id} data-testid="plan-row">
              <Td>
                {b.title}
                <div className="text-caption text-fg-2">{b.section}</div>
              </Td>
              <Td>
                {b.editable ? (
                  <Input
                    type="date"
                    aria-label={pl.start(b)}
                    defaultValue={b.start}
                    onBlur={(e) => {
                      if (e.target.value && e.target.value !== b.start)
                        void act(() => invoke('plan_task_change', { id: b.id, change: { planned_start: e.target.value } }))
                    }}
                  />
                ) : (
                  dayLabel(b.start)
                )}
              </Td>
              <Td>{dayLabel(b.end)}</Td>
              <Td>
                {b.editable ? (
                  <Input
                    type="date"
                    aria-label={pl.due(b)}
                    defaultValue={b.due ?? ''}
                    onBlur={(e) => {
                      if (e.target.value && e.target.value !== b.due)
                        void act(() => invoke('plan_task_change', { id: b.id, change: { due: e.target.value } }))
                    }}
                  />
                ) : b.due ? (
                  dayLabel(b.due)
                ) : (
                  '—'
                )}
              </Td>
              <Td>
                {pl.status(b.status)}
                {(b.warnings ?? []).map((w) => (
                  <div key={w} className="text-caption text-warning-fg">
                    {pl.warning(w)}
                  </div>
                ))}
              </Td>
              <Td num>{b.lag_days > 0 ? pl.lag(b.lag_days) : '—'}</Td>
              <Td>{(b.blocked_by ?? []).map((x) => title.get(x) ?? '…').join(', ') || '—'}</Td>
            </tr>
          ))}
        </tbody>
      </Table>
      {v.milestones.length > 0 && (
        <Table aria-label={pl.milestones}>
          <thead>
            <tr>
              <Th>{pl.milestones}</Th>
              <Th>{pl.colDue}</Th>
            </tr>
          </thead>
          <tbody>
            {v.milestones.map((m) => (
              <tr key={m.id}>
                <Td>
                  {m.title}
                  <div className="text-caption text-fg-2">{pl.milestoneKind(m.kind)}</div>
                </Td>
                <Td>
                  {m.editable ? (
                    <Input
                      type="date"
                      aria-label={`${pl.milestoneKind(m.kind)} «${m.title}»`}
                      defaultValue={m.date}
                      onBlur={(e) => {
                        const date = e.target.value
                        if (!date || date === m.date) return
                        void act(() =>
                          m.kind === 'key_result'
                            ? invoke('plan_kr_date', { id: m.id, dueDate: date })
                            : invoke('plan_milestone_change', { id: m.id, patch: { date } }),
                        )
                      }}
                    />
                  ) : (
                    `${dayLabel(m.date)}${m.time ? ` ${m.time}` : ''}`
                  )}
                </Td>
              </tr>
            ))}
          </tbody>
        </Table>
      )}
    </div>
  )
}

function WeekLoads({ v }: { v: PlanView }) {
  const shown = v.weeks.filter((w) => w.hours > 0 || w.meeting_hours > 0).slice(0, 8)
  if (!shown.length) return null
  return (
    <Section title={pl.loadTitle} lead={pl.loadLead}>
      <ul className="m-0 flex list-none flex-col gap-1 p-0 text-small" data-testid="week-loads">
        {shown.map((w) => (
          <li key={w.start} className={cn('week-load', w.over && 'over')}>
            <span className="week-load-bar" aria-hidden>
              <span style={{ width: `${Math.min(100, (w.hours / Math.max(w.capacity_h, 1)) * 100)}%` }} />
            </span>
            {pl.weekLoad(w)}
          </li>
        ))}
      </ul>
    </Section>
  )
}

function Links({ v, act }: { v: PlanView; act: (f: () => Promise<unknown>) => Promise<void> }) {
  const tasks = v.bars.filter((b) => b.kind === 'task')
  const [who, setWho] = useState('')
  const [what, setWhat] = useState('')
  if (tasks.length < 2 && !v.links.length) return null
  const title = (id: string) => v.bars.find((b) => b.id === id)?.title ?? '…'
  const open = tasks.filter((b) => b.status !== 'done')
  return (
    <Section title={pl.links} lead={pl.linksLead}>
      {v.links.length > 0 && (
        <ul className="list" aria-label={pl.links}>
          {v.links.map((l) => (
            <li key={`${l.from}-${l.to}`} className={cn('lh-row', l.status === 'proposed' && 'proposed-link')} data-testid={`plan-link-${l.status}`}>
              <span className="title">
                {pl.linkText(title(l.to), title(l.from))}
                {l.status === 'proposed' && (
                  <span className="text-caption text-fg-2">
                    {' '}
                    · {pl.proposed}
                    {l.reason ? `: ${l.reason}` : ''}
                  </span>
                )}
              </span>
              <span className="meta">
                {l.status === 'proposed' ? (
                  <>
                    <Button size="sm" variant="primary" onClick={() => void act(() => invoke('plan_link', { action: 'confirm', taskId: l.to, blockedBy: l.from }))}>
                      {pl.confirm}
                    </Button>
                    <Button size="sm" variant="ghost" onClick={() => void act(() => invoke('plan_link', { action: 'reject', taskId: l.to, blockedBy: l.from }))}>
                      {pl.reject}
                    </Button>
                  </>
                ) : (
                  <Button
                    size="sm"
                    variant="ghost"
                    aria-label={pl.unlink(title(l.to), title(l.from))}
                    onClick={() => void act(() => invoke('plan_link', { action: 'remove', taskId: l.to, blockedBy: l.from }))}
                  >
                    ✕
                  </Button>
                )}
              </span>
            </li>
          ))}
        </ul>
      )}
      {open.length >= 1 && tasks.length >= 2 && (
        <form
          className="btn-row mt-2"
          onSubmit={(e) => {
            e.preventDefault()
            if (!who || !what) return
            void act(() => invoke('plan_link', { action: 'add', taskId: who, blockedBy: what })).then(() => {
              setWho('')
              setWhat('')
            })
          }}
        >
          <NativeSelect aria-label={pl.linkWho} value={who} onChange={(e) => setWho(e.target.value)}>
            <option value="">{pl.linkWho}…</option>
            {open.map((b) => (
              <option key={b.id} value={b.id}>
                {b.title}
              </option>
            ))}
          </NativeSelect>
          <span className="text-small text-fg-2">{pl.waits}</span>
          <NativeSelect aria-label={pl.linkWhat} value={what} onChange={(e) => setWhat(e.target.value)}>
            <option value="">{pl.linkWhat}…</option>
            {tasks
              .filter((b) => b.id !== who)
              .map((b) => (
                <option key={b.id} value={b.id}>
                  {b.title}
                </option>
              ))}
          </NativeSelect>
          <Button type="submit" disabled={!who || !what}>
            {pl.link}
          </Button>
        </form>
      )}
    </Section>
  )
}

function AddMilestone({ v, act, onAdded }: { v: PlanView; act: (f: () => Promise<unknown>) => Promise<void>; onAdded: () => void }) {
  const [project, setProject] = useState(v.projects[0]?.id ?? '')
  const [title, setTitle] = useState('')
  const [date, setDate] = useState('')
  if (!v.projects.length) return null
  return (
    <Section title={pl.addMilestone}>
      <form
        className="btn-row"
        onSubmit={(e) => {
          e.preventDefault()
          if (!title.trim() || !date || !project) return
          void act(() => invoke('plan_milestone_add', { milestone: { project_id: project, title: title.trim(), date } })).then(() => {
            setTitle('')
            setDate('')
            onAdded()
          })
        }}
      >
        {v.projects.length > 1 && (
          <NativeSelect aria-label={pl.milestoneProject} value={project} onChange={(e) => setProject(e.target.value)}>
            {v.projects.map((p) => (
              <option key={p.id} value={p.id}>
                {p.outcome}
              </option>
            ))}
          </NativeSelect>
        )}
        <Input aria-label={pl.milestoneTitle} placeholder={pl.milestoneTitle} value={title} onChange={(e) => setTitle(e.target.value)} className="max-w-60" />
        <Input type="date" aria-label={pl.milestoneDate} value={date} onChange={(e) => setDate(e.target.value)} className="max-w-40" />
        <Button type="submit" disabled={!title.trim() || !date}>
          {pl.add}
        </Button>
      </form>
    </Section>
  )
}
