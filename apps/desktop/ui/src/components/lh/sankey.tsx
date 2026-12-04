import { sankey, sankeyLinkHorizontal, type SankeyLink, type SankeyNode } from 'd3-sankey'
import { useMemo, useState } from 'react'
import { ErrorLine, Section, Table, Td, Th, useLoad } from '@/components/lh/page'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { toast } from '@/components/ui/toast'
import { invoke } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { fl, type FlowQuery, type Flows, type FlowsView, type UnassignedMeeting } from '@/lib/plan'
import { cn } from '@/lib/utils'

const W = 640
const H = 260

type N = SankeyNode<{ id: string; label: string; kind: string; value0: number }, object>
type L = SankeyLink<{ id: string; label: string; kind: string; value0: number }, object>

/** Seven node tones from the design tokens, by kind and order. */
const KIND_CLASS: Record<string, string> = {
  period: 'k-period',
  area: 'k-area',
  project: 'k-project',
  activity: 'k-activity',
  goal: 'k-goal',
}

/** The Sankey of one period: d3-sankey lays out, SVG in the design system draws. */
export function SankeyChart({ f, focus }: { f: Flows; focus?: string }) {
  const layout = useMemo(() => {
    if (!f.links.length) return null
    const nodes = f.nodes.map((n) => ({ id: n.id, label: n.label, kind: n.kind, value0: n.value }))
    const links = f.links.map((l) => ({ source: l.source, target: l.target, value: l.value }))
    const gen = sankey<{ id: string; label: string; kind: string; value0: number }, object>()
      .nodeId((n) => n.id)
      .nodeWidth(10)
      .nodePadding(12)
      .extent([
        [1, 8],
        [W - 1, H - 8],
      ])
    return gen({ nodes: nodes.map((n) => ({ ...n })), links: links.map((l) => ({ ...l })) })
  }, [f])
  if (!layout) return <p className="m-0 text-fg-2">{fl.empty}</p>
  const path = sankeyLinkHorizontal()
  const focusId = focus ? `goal:${focus}` : null
  return (
    <svg viewBox={`0 0 ${W} ${H}`} className="sankey" role="img" aria-label={fl.chart(f.label)} data-testid="sankey">
      <g className="sankey-links">
        {(layout.links as L[]).map((l, i) => {
          const t = l.target as N
          const hot = focusId ? t.id === focusId : false
          return (
            <path
              key={i}
              d={path(l as never) ?? ''}
              strokeWidth={Math.max(1, l.width ?? 1)}
              className={cn('sankey-link', KIND_CLASS[t.kind], hot && 'focus', focusId && !hot && 'dim')}
            >
              <title>{`${(l.source as N).label} → ${t.label}: ${fl.value(l.value, f.measure)}`}</title>
            </path>
          )
        })}
      </g>
      {(layout.nodes as N[]).map((n) => {
        const right = (n.x0 ?? 0) > W / 2
        return (
          <g key={n.id} className={cn('sankey-node', KIND_CLASS[n.kind])}>
            <rect x={n.x0} y={n.y0} width={(n.x1 ?? 0) - (n.x0 ?? 0)} height={Math.max(1, (n.y1 ?? 0) - (n.y0 ?? 0))} rx={2} />
            <text
              x={right ? (n.x0 ?? 0) - 6 : (n.x1 ?? 0) + 6}
              y={((n.y0 ?? 0) + (n.y1 ?? 0)) / 2}
              dy="0.35em"
              textAnchor={right ? 'end' : 'start'}
              className="sankey-label"
            >
              {n.label} · {fl.value(n.value0, f.measure)}
            </text>
          </g>
        )
      })}
    </svg>
  )
}

function FlowTable({ f }: { f: Flows }) {
  const label = new Map(f.nodes.map((n) => [n.id, n.label]))
  return (
    <Table aria-label={fl.table}>
      <thead>
        <tr>
          <Th>{fl.colFrom}</Th>
          <Th>{fl.colTo}</Th>
          <Th num>{fl.colValue}</Th>
        </tr>
      </thead>
      <tbody>
        {f.links.map((l) => (
          <tr key={`${l.source}>${l.target}`}>
            <Td>{label.get(l.source)}</Td>
            <Td>{label.get(l.target)}</Td>
            <Td num>{fl.value(l.value, f.measure)}</Td>
          </tr>
        ))}
      </tbody>
    </Table>
  )
}

/**
 * «Куда ушло время» (spec: reflection-flows): the flows of a period computed by the daemon —
 * period, measure (hours or counts), view (by activity or by goal), comparison with the
 * period before, meetings without a project with «Привязать» (the rule is remembered) and
 * observations the model phrases from the computed numbers only.
 */
export function FlowsPanel({
  initialPeriod = 'week',
  goal,
  title = fl.title,
  lead = fl.lead,
}: {
  initialPeriod?: string
  /** Goal reflection: the goal view with this goal's flow highlighted. */
  goal?: string
  title?: string
  lead?: string
}) {
  const [q, setQ] = useState<FlowQuery>({
    period: initialPeriod,
    measure: 'hours',
    view: goal ? 'goal' : 'activity',
    compare: false,
    goal,
  })
  const [asTable, setAsTable] = useState(false)
  const [observation, setObservation] = useState<{ text: string; source: string } | null>(null)
  const [observing, setObserving] = useState(false)
  const key = JSON.stringify(q)
  const { data, setData, error } = useLoad(() => invoke('flows_get', { query: q }), key)
  const set = (p: Partial<FlowQuery>) => {
    setObservation(null)
    setQ((o) => ({ ...o, ...p }))
  }
  const observe = async () => {
    setObserving(true)
    try {
      setObservation(await invoke('flows_observe', { query: q }))
    } catch (e) {
      toast({ title: commandError(e), variant: 'danger' })
    } finally {
      setObserving(false)
    }
  }
  return (
    <Section title={title} lead={lead} data-testid="flows">
      <div className="plan-toolbar">
        <NativeSelect aria-label={fl.period} value={q.period} onChange={(e) => set({ period: e.target.value })}>
          {Object.entries(fl.periods).map(([k, v]) => (
            <option key={k} value={k}>
              {v}
            </option>
          ))}
        </NativeSelect>
        {q.period === 'custom' && (
          <>
            <Input type="date" aria-label={fl.from} value={q.from ?? ''} onChange={(e) => set({ from: e.target.value })} className="max-w-40" />
            <Input type="date" aria-label={fl.to} value={q.to ?? ''} onChange={(e) => set({ to: e.target.value })} className="max-w-40" />
          </>
        )}
        <div role="group" aria-label={fl.measure} className="seg">
          {(['hours', 'count'] as const).map((m) => (
            <Button key={m} size="sm" variant={q.measure === m ? 'primary' : 'ghost'} aria-pressed={q.measure === m} onClick={() => set({ measure: m })}>
              {m === 'hours' ? fl.hours : fl.count}
            </Button>
          ))}
        </div>
        {!goal && (
          <div role="group" aria-label={fl.viewLabel} className="seg">
            {(['activity', 'goal'] as const).map((m) => (
              <Button key={m} size="sm" variant={q.view === m ? 'primary' : 'ghost'} aria-pressed={q.view === m} onClick={() => set({ view: m })}>
                {m === 'activity' ? fl.viewActivity : fl.viewGoal}
              </Button>
            ))}
          </div>
        )}
        <label className="flex items-center gap-1.5 text-small">
          <input type="checkbox" className="lh-check" checked={q.compare} onChange={(e) => set({ compare: e.target.checked })} />
          {fl.compare}
        </label>
        <Button size="sm" variant="ghost" aria-pressed={asTable} onClick={() => setAsTable((x) => !x)}>
          {asTable ? fl.showChart : fl.showTable}
        </Button>
      </div>
      {error && <ErrorLine text={error} />}
      {q.period === 'custom' && (!q.from || !q.to) ? null : data ? (
        <FlowsBody v={data} asTable={asTable} goal={goal} onRefresh={async () => setData(await invoke('flows_get', { query: q }))} />
      ) : (
        !error && <p className="text-fg-2">…</p>
      )}
      {data && data.current.total > 0 && (
        <div className="stack mt-2">
          {observation ? (
            <div className="lh-card p-3" data-testid="observation">
              <p className="m-0 whitespace-pre-line">{observation.text}</p>
              {observation.source === 'template' && <p className="mt-1 mb-0 text-caption text-fg-2">{fl.observeTemplate}</p>}
            </div>
          ) : (
            <div className="btn-row">
              <Button size="sm" onClick={() => void observe()} disabled={observing}>
                {observing ? fl.observing : fl.observe}
              </Button>
            </div>
          )}
        </div>
      )}
    </Section>
  )
}

function FlowsBody({ v, asTable, goal, onRefresh }: { v: FlowsView; asTable: boolean; goal?: string; onRefresh: () => Promise<void> }) {
  const f = v.current
  return (
    <div className="stack">
      <div className="between text-small">
        <b className="font-medium">{f.label}</b>
        <span className="text-fg-2">{fl.total(f.total, f.measure)}</span>
      </div>
      {asTable ? <FlowTable f={f} /> : <SankeyChart f={f} focus={goal} />}
      {f.measure === 'hours' && <p className="m-0 text-caption text-fg-2">{fl.hoursNote}</p>}
      {v.previous && (
        <div className="stack" data-testid="flows-previous">
          <div className="between text-small">
            <b className="font-medium">{fl.previous(v.previous.label)}</b>
            <span className="text-fg-2">{fl.total(v.previous.total, v.previous.measure)}</span>
          </div>
          {asTable ? <FlowTable f={v.previous} /> : <SankeyChart f={v.previous} focus={goal} />}
        </div>
      )}
      {v.unassigned.length > 0 && <Unassigned v={v} onBound={onRefresh} />}
    </div>
  )
}

function Unassigned({ v, onBound }: { v: FlowsView; onBound: () => Promise<void> }) {
  return (
    <div className="stack" data-testid="unassigned">
      <div>
        <b className="text-small font-medium">{fl.unassigned}</b>
        <p className="m-0 text-caption text-fg-2">{fl.unassignedLead}</p>
      </div>
      <ul className="list">
        {v.unassigned.slice(0, 10).map((m) => (
          <BindRow key={m.key} m={m} v={v} onBound={onBound} />
        ))}
      </ul>
    </div>
  )
}

function BindRow({ m, v, onBound }: { m: UnassignedMeeting; v: FlowsView; onBound: () => Promise<void> }) {
  const [project, setProject] = useState(m.suggestions[0] ?? '')
  const [by, setBy] = useState<'title' | 'keyword'>('title')
  const [err, setErr] = useState<string | null>(null)
  const bind = async () => {
    setErr(null)
    try {
      await invoke('flow_rule_add', { rule: { kind: by, value: m.title, project } })
      toast({ title: fl.bound(m.title), variant: 'success' })
      await onBound()
    } catch (e) {
      setErr(commandError(e))
    }
  }
  const ordered = [...m.suggestions.map((k) => v.projects.find((p) => p.key === k)).filter(Boolean), ...v.projects.filter((p) => !m.suggestions.includes(p.key))] as {
    key: string
    name: string
  }[]
  return (
    <li className="lh-row flex-wrap" data-testid="unassigned-meeting">
      <span className="title">
        {m.title}
        <span className="text-caption text-fg-2">
          {' '}
          · {m.date} · {fl.minutes(m.minutes)}
          {m.attendees > 0 && ` · ${fl.attendees(m.attendees)}`}
        </span>
      </span>
      <span className="meta">
        <NativeSelect aria-label={fl.bindTo(m.title)} value={project} onChange={(e) => setProject(e.target.value)}>
          <option value="">—</option>
          {ordered.map((p) => (
            <option key={p.key} value={p.key}>
              {p.name}
            </option>
          ))}
        </NativeSelect>
        <NativeSelect aria-label={fl.bindBy} value={by} onChange={(e) => setBy(e.target.value as 'title' | 'keyword')}>
          <option value="title">{fl.bindBy} {fl.byTitle}</option>
          <option value="keyword">{fl.bindBy} {fl.byKeyword}</option>
        </NativeSelect>
        <Button size="sm" disabled={!project} onClick={() => void bind()}>
          {fl.bind}
        </Button>
      </span>
      {err && <ErrorLine text={err} />}
    </li>
  )
}
