import { useEffect, useState } from 'react'
import { navigate } from '@/app/route'
import { Empty, ErrorLine, num, Page, Table, Td, Th, useLoad, usd } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { invoke, type ThreadEvent, type TurnSummary } from '@/lib/api'
import { commandError, shortTime, truncate } from '@/lib/chat/format'
import { t } from '@/strings'

const STATUS_VARIANT = {
  running: 'info',
  finished: 'success',
  failed: 'danger',
  stopped: 'neutral',
  interrupted: 'warning',
} as const

/** Activity (Extended): recent turns of all threads and the trace of the selected one. */
export function ActivityPage() {
  const { data, error, reload } = useLoad(() => invoke('activity', { limit: 100 }))
  const [selected, setSelected] = useState<TurnSummary | null>(null)
  const turns = data?.turns ?? null

  return (
    <Page
      wide
      title={t.navActivity}
      lead={t.activityLead}
      actions={
        <Button size="sm" onClick={() => void reload()}>
          {t.refresh}
        </Button>
      }
    >
      {error && <ErrorLine text={error} />}
      {turns && !turns.length && <Empty>{t.activityEmpty}</Empty>}
      {turns && turns.length > 0 && (
        <div className="flex flex-col gap-4">
          <Table aria-label={t.navActivity}>
            <thead>
              <tr>
                <Th>{t.time}</Th>
                <Th>{t.activityThread}</Th>
                <Th>{t.model}</Th>
                <Th>{t.activityStatus}</Th>
                <Th num>{t.activityTools}</Th>
                <Th num>{t.tokens}</Th>
                <Th num>{t.cost}</Th>
              </tr>
            </thead>
            <tbody>
              {turns.map((r) => {
                const on = selected?.turn_id === r.turn_id
                return (
                  <tr key={r.turn_id} className={on ? 'bg-selected' : undefined} data-testid="activity-row">
                    <Td num>{shortTime(r.started_at)}</Td>
                    <Td>
                      <Button
                        variant="link"
                        size="sm"
                        aria-pressed={on}
                        className="max-w-60 truncate"
                        onClick={() => setSelected(r)}
                      >
                        {r.thread_title || t.untitled}
                      </Button>
                    </Td>
                    <Td className="font-mono text-small">{r.model}</Td>
                    <Td>
                      <Badge variant={STATUS_VARIANT[r.status] ?? 'neutral'}>{t.turnStatus[r.status] ?? r.status}</Badge>
                    </Td>
                    <Td num>{r.tool_calls}</Td>
                    <Td num>
                      {r.input_tokens == null ? '—' : `${num(r.input_tokens)} → ${num(r.output_tokens)}`}
                    </Td>
                    <Td num>{r.cost_usd == null ? '—' : usd(r.cost_usd)}</Td>
                  </tr>
                )
              })}
            </tbody>
          </Table>
          <Trace turn={selected} />
        </div>
      )}
    </Page>
  )
}

function Trace({ turn }: { turn: TurnSummary | null }) {
  const [events, setEvents] = useState<ThreadEvent[] | null>(null)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    if (!turn) return
    let live = true
    invoke('get_events', { threadId: turn.thread_id, after: 0 }).then(
      (evs) => {
        if (!live) return
        setError(null)
        setEvents(evs.filter((e) => e.turn_id === turn.turn_id))
      },
      (e) => live && setError(commandError(e)),
    )
    return () => {
      live = false
    }
  }, [turn])

  return (
    <aside aria-label={t.activityTrace} className="rounded-md border border-line bg-surface p-3" data-testid="trace">
      <h2 className="m-0 text-body-lg font-semibold">{t.activityTrace}</h2>
      {!turn && <p className="mb-0 text-small text-fg-2">{t.activityTraceEmpty}</p>}
      {turn && (
        <>
          <dl className="mt-2 mb-0 grid grid-cols-[auto_1fr] gap-x-3 gap-y-0.5 text-small">
            <dt className="text-fg-2">{t.model}</dt>
            <dd className="m-0 font-mono">{turn.model}</dd>
            <dt className="text-fg-2">{t.tokens}</dt>
            <dd className="m-0 tabular">
              {turn.input_tokens == null ? '—' : `${num(turn.input_tokens)} → ${num(turn.output_tokens)}`}
            </dd>
            <dt className="text-fg-2">{t.cost}</dt>
            <dd className="m-0 tabular">{turn.cost_usd == null ? t.noPrice : usd(turn.cost_usd)}</dd>
            {turn.error && (
              <>
                <dt className="text-fg-2">{t.errorTitle}</dt>
                <dd className="m-0 text-danger-fg">{`[${turn.error_class}] ${turn.error}`}</dd>
              </>
            )}
          </dl>
          {error && <ErrorLine text={error} />}
          <ol className="m-0 mt-3 flex list-none flex-col gap-2 p-0" aria-label={t.activityTrace}>
            {(events ?? []).map((e) => (
              <TraceStep key={e.seq} e={e} />
            ))}
          </ol>
          <Button
            size="sm"
            className="mt-3"
            onClick={() => navigate({ page: 'chat', threadId: turn.thread_id })}
          >
            {t.activityOpenThread}
          </Button>
        </>
      )}
    </aside>
  )
}

function TraceStep({ e }: { e: ThreadEvent }) {
  const label = t.traceEvent[e.type] ?? e.type
  const tool = typeof e.tool === 'string' ? e.tool : null
  let body: string | null = null
  if (e.type === 'tool_call' || e.type === 'approval_requested') body = JSON.stringify(e.args ?? {}, null, 2)
  else if (e.type === 'tool_result') body = truncate(e.content, 400)
  else if (e.type === 'assistant_message') body = truncate(e.text, 200)
  else if (e.type === 'turn_failed') body = `[${String(e.class)}] ${String(e.message)}`
  else if (e.type === 'memory_context') body = (e.fact_ids as string[] | undefined)?.join(', ') ?? ''
  const extra =
    e.type === 'tool_result' && typeof e.duration_ms === 'number'
      ? ` · ${e.duration_ms} мс${e.is_error ? ` · ${t.toolError}` : ''}`
      : e.type === 'approval_resolved'
        ? ` · ${String(e.decision)}`
        : ''
  return (
    <li className="border-l-2 border-line pl-2 text-small" data-testid="trace-step" data-type={e.type}>
      <span className="font-medium">{label}</span>
      {tool && <span className="font-mono"> {tool}</span>}
      <span className="text-fg-2 tabular">{extra}</span>
      {body && (
        <pre className="m-0 mt-1 max-h-40 overflow-auto rounded-sm bg-inset p-1.5 font-mono text-caption whitespace-pre-wrap">
          {body}
        </pre>
      )}
    </li>
  )
}
