import { useMode } from '@/app/mode'
import { Empty, ErrorLine, Page, Section, Table, Td, Th, useLoad } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { invoke } from '@/lib/api'
import { shortDate } from '@/lib/chat/format'
import { byContext } from '@/lib/tasks'
import { t } from '@/strings'

/** Actions: next actions by context; Extended mode shows them as a table with more columns. */
export function ActionsPage() {
  const [mode] = useMode()
  const { data, error } = useLoad(() => invoke('tasks_list', { status: 'next' }))
  const groups = data ? byContext(data, t.actionsNoContext) : []

  return (
    <Page wide={mode === 'extended'} title={t.navActions} lead={t.actionsLead}>
      {error && <ErrorLine text={error} />}
      {data && !data.length && <Empty>{t.actionsEmpty}</Empty>}
      {data && data.length > 0 && mode === 'simple' && (
        <div className="flex flex-col gap-4">
          {groups.map(([ctx, items]) => (
            <Section key={ctx} title={ctx}>
              <ul className="m-0 flex list-none flex-col gap-1 p-0" aria-label={ctx}>
                {items.map((i) => (
                  <li key={i.id} className="flex items-center gap-2 rounded-sm border border-line bg-surface px-3 py-2" data-testid="action">
                    <span className="flex-1">{i.title}</span>
                    {i.due?.display && <Badge variant="outline">{i.due.display}</Badge>}
                    {i.estimate_min ? <span className="text-small text-fg-2 tabular">{t.minutes(i.estimate_min)}</span> : null}
                  </li>
                ))}
              </ul>
            </Section>
          ))}
        </div>
      )}
      {data && data.length > 0 && mode === 'extended' && (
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
            {groups.flatMap(([, items]) =>
              items.map((i) => (
                <tr key={i.id} data-testid="action">
                  <Td>{i.title}</Td>
                  <Td>{i.contexts.join(', ') || '—'}</Td>
                  <Td className="tabular">{i.due?.display ?? i.due?.value ?? '—'}</Td>
                  <Td>{i.energy ? (t.energy[i.energy] ?? i.energy) : '—'}</Td>
                  <Td num>{i.estimate_min ? t.minutes(i.estimate_min) : '—'}</Td>
                  <Td className="tabular">{shortDate(i.created_at)}</Td>
                </tr>
              )),
            )}
          </tbody>
        </Table>
      )}
    </Page>
  )
}
