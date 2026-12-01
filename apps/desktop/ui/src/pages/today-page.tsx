import { Extended } from '@/app/mode'
import { ErrorLine, Page, Section, useLoad } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { invoke } from '@/lib/api'
import { reasonText, urgencyOf } from '@/lib/tasks'
import { t } from '@/strings'

/** How many ranked actions Today shows. */
const NOW_LIMIT = 5

/** Today: Inbox count, the daemon's "what now" ranking (`GET /v1/now`), stalled projects, waiting items. */
export function TodayPage() {
  const { data, error } = useLoad(async () => {
    const [inbox, now, waiting] = await Promise.all([
      invoke('inbox_list', { status: 'inbox' }),
      invoke('tasks_now', { limit: NOW_LIMIT }),
      invoke('tasks_list', { status: 'waiting' }),
    ])
    return { inbox, now, waiting }
  })

  return (
    <Page title={t.navToday} lead={t.todayLead}>
      {error && <ErrorLine text={error} />}
      {data && (
        <>
          <a
            href="#/inbox"
            className="flex items-center justify-between rounded-md border border-line bg-surface px-4 py-3 text-fg no-underline hover:bg-hover"
          >
            <span className="font-medium">{t.todayInbox(data.inbox.length)}</span>
            <span className="text-accent-text">{t.todayInboxOpen}</span>
          </a>
          <Section
            title={t.todayNow}
            lead={data.now.total > data.now.actions.length ? t.todayNowMore(data.now.total - data.now.actions.length) : undefined}
          >
            {!data.now.actions.length ? (
              <p className="m-0 text-fg-2">{t.todayNoNow}</p>
            ) : (
              <ol className="m-0 flex list-none flex-col gap-1 p-0" aria-label={t.todayNow}>
                {data.now.actions.map(({ item: i, project, reasons }) => {
                  const u = urgencyOf(reasons)
                  return (
                    <li key={i.id} className="rounded-sm border border-line bg-surface px-3 py-2" data-testid="now-item">
                      <div className="flex items-center gap-2">
                        <span className="flex-1">{i.title}</span>
                        {i.contexts[0] && <Badge variant="outline">{i.contexts[0]}</Badge>}
                        {u === 'overdue' && <Badge variant="danger">{`${t.overdue}: ${i.due?.display ?? i.due?.value}`}</Badge>}
                        {u === 'today' && <Badge variant="warning">{t.dueToday}</Badge>}
                      </div>
                      {project && <div className="mt-1 text-small text-fg-2">{t.todayProject(project.outcome)}</div>}
                      <Extended>
                        {reasons.length > 0 && (
                          <div className="mt-1 text-small text-fg-2">
                            {t.todayWhy(reasons.map(reasonText).join(', '))}
                            {i.due?.text ? ` · «${i.due.text}»` : ''}
                          </div>
                        )}
                      </Extended>
                    </li>
                  )
                })}
              </ol>
            )}
          </Section>
          {data.now.stalled_projects.length > 0 && (
            <Section title={t.todayStalled} lead={t.todayStalledLead}>
              <ul className="m-0 flex list-none flex-col gap-1 p-0" aria-label={t.todayStalled}>
                {data.now.stalled_projects.map((p) => (
                  <li key={p.id} className="rounded-sm border border-line bg-surface px-3 py-2">
                    {p.outcome}
                  </li>
                ))}
              </ul>
            </Section>
          )}
          <Section title={t.todayWaiting}>
            {!data.waiting.length ? (
              <p className="m-0 text-fg-2">{t.todayNoWaiting}</p>
            ) : (
              <ul className="m-0 flex list-none flex-col gap-1 p-0" aria-label={t.todayWaiting}>
                {data.waiting.map((i) => (
                  <li key={i.id} className="rounded-sm border border-line bg-surface px-3 py-2">
                    {i.waiting_on ? <b className="font-medium">{i.waiting_on}</b> : null}
                    {i.waiting_on ? ' — ' : ''}
                    {i.title}
                    {i.due?.display && <span className="text-small text-fg-2"> · {i.due.display}</span>}
                  </li>
                ))}
              </ul>
            )}
          </Section>
        </>
      )}
    </Page>
  )
}
