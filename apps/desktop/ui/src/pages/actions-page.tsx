import { useState } from 'react'
import { useMode } from '@/app/mode'
import { Empty, ErrorLine, Page, Section, Table, Td, Th, useLoad } from '@/components/lh/page'
import { Button } from '@/components/ui/button'
import { invoke, type TaskItem } from '@/lib/api'
import { shortDate } from '@/lib/chat/format'
import { byContext } from '@/lib/tasks'
import { t } from '@/strings'
import { ActionRow, useComplete } from './today-page'

const ALL = ''

/**
 * Actions (prototype next.html): next actions by context with a context filter ("what now");
 * Extended mode shows one table with more columns. Waiting and Someday open below.
 */
export function ActionsPage() {
  const [mode] = useMode()
  const { data, error } = useLoad(async () => {
    const [next, waiting, someday] = await Promise.all([
      invoke('tasks_list', { status: 'next' }),
      invoke('tasks_list', { status: 'waiting' }),
      invoke('tasks_list', { status: 'someday' }),
    ])
    return { next, waiting, someday }
  })
  const [ctx, setCtx] = useState(ALL)
  const [list, setList] = useState<'waiting' | 'someday' | null>(null)
  const { done, complete, error: doneError } = useComplete()
  const groups = data ? byContext(data.next, t.actionsNoContext) : []
  const shown = ctx === ALL ? groups : groups.filter(([c]) => c === ctx)

  return (
    <Page wide title={t.actionsHeading} lead={t.actionsLead}>
      {(error || doneError) && <ErrorLine text={(error || doneError)!} />}
      {data && !data.next.length && <Empty>{t.actionsEmpty}</Empty>}
      {data && data.next.length > 0 && (
        <>
          <div className="flex flex-wrap items-center gap-2">
            <div className="seg" role="group" aria-label={t.actionsContext}>
              {[ALL, ...groups.map(([c]) => c)].map((c) => (
                <button key={c || 'all'} type="button" aria-pressed={ctx === c} onClick={() => setCtx(c)}>
                  {c || t.actionsAll}
                </button>
              ))}
            </div>
          </div>
          {mode === 'simple' ? (
            shown.map(([c, items]) => (
              <Section key={c} title={c} aside={<span className="tabular">{items.length}</span>} first>
                <ul className="list" aria-label={c}>
                  {items.map((i) => (
                    <ActionRow
                      key={i.id}
                      item={i}
                      testId="action"
                      showContext={false}
                      done={done.has(i.id)}
                      onDone={() => void complete(i.id)}
                    />
                  ))}
                </ul>
              </Section>
            ))
          ) : (
            <Table aria-label={t.navActions}>
              <thead>
                <tr>
                  <Th>{t.actionsTitle}</Th>
                  <Th>{t.actionsContext}</Th>
                  <Th>{t.actionsDue}</Th>
                  <Th>{t.actionsEnergy}</Th>
                  <Th num>{t.actionsEstimate}</Th>
                  <Th>{t.actionsCreated}</Th>
                </tr>
              </thead>
              <tbody>
                {shown.flatMap(([, items]) =>
                  items.map((i) => (
                    <tr key={i.id} data-testid="action">
                      <Td>{i.title}</Td>
                      <Td>{i.contexts[0] ? <span className="chip ctx">{i.contexts.join(', ')}</span> : '—'}</Td>
                      <Td className="tabular">{i.due?.display ?? i.due?.value ?? '—'}</Td>
                      <Td>{i.energy ? (t.energy[i.energy] ?? i.energy) : '—'}</Td>
                      <Td num>{i.estimate_min ? t.minutes(i.estimate_min) : '—'}</Td>
                      <Td className="text-fg-2">{shortDate(i.created_at)}</Td>
                    </tr>
                  )),
                )}
              </tbody>
            </Table>
          )}
        </>
      )}
      {data && (
        <section className="mt-2">
          <div className="btn-row">
            <Button variant="ghost" aria-pressed={list === 'waiting'} onClick={() => setList(list === 'waiting' ? null : 'waiting')}>
              {t.actionsWaiting(data.waiting.length)}
            </Button>
            <Button variant="ghost" aria-pressed={list === 'someday'} onClick={() => setList(list === 'someday' ? null : 'someday')}>
              {t.actionsSomeday(data.someday.length)}
            </Button>
          </div>
          {list && <PlainList items={list === 'waiting' ? data.waiting : data.someday} label={list === 'waiting' ? t.todayWaiting : t.clarifyKind.someday} />}
        </section>
      )}
    </Page>
  )
}

function PlainList({ items, label }: { items: TaskItem[]; label: string }) {
  if (!items.length) return <p className="mt-2 mb-0 text-fg-2">{t.listEmpty}</p>
  return (
    <ul className="list mt-2" aria-label={label}>
      {items.map((i) => (
        <li key={i.id} className="lh-row">
          <span className="title">
            {i.waiting_on ? <b className="font-medium">{i.waiting_on} — </b> : null}
            {i.title}
          </span>
          {i.due?.display && <span className="meta">{t.dueLabel(i.due.display)}</span>}
        </li>
      ))}
    </ul>
  )
}
