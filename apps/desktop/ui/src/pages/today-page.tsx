import { Extended } from '@/app/mode'
import { ErrorLine, Page, Section, useLoad } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { invoke } from '@/lib/api'
import { dueNow, localDate } from '@/lib/tasks'
import { t } from '@/strings'

/** Today: Inbox count, overdue and due-today actions, waiting items (preliminary selection). */
export function TodayPage() {
  const { data, error } = useLoad(async () => {
    const [inbox, next, waiting] = await Promise.all([
      invoke('inbox_list', { status: 'inbox' }),
      invoke('tasks_list', { status: 'next' }),
      invoke('tasks_list', { status: 'waiting' }),
    ])
    return { inbox, next, waiting }
  })
  const today = localDate(new Date())
  const due = data ? dueNow(data.next, today) : []

  return (
    <Page title={t.navToday} lead={t.todayLead}>
      <p className="m-0 rounded-md border border-info-border bg-info-bg px-3 py-2 text-small text-info-fg" role="note">
        {t.todayPreview}
      </p>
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
          <Section title={t.todayDue}>
            {!due.length ? (
              <p className="m-0 text-fg-2">{t.todayNoDue}</p>
            ) : (
              <ul className="m-0 flex list-none flex-col gap-1 p-0" aria-label={t.todayDue}>
                {due.map((i) => (
                  <li key={i.id} className="rounded-sm border border-line bg-surface px-3 py-2" data-testid="due-item">
                    <div className="flex items-center gap-2">
                      <span className="flex-1">{i.title}</span>
                      {i.contexts[0] && <Badge variant="outline">{i.contexts[0]}</Badge>}
                      <Badge variant={i.urgency === 'overdue' ? 'danger' : 'warning'}>
                        {i.urgency === 'overdue' ? `${t.overdue}: ${i.due?.display ?? i.due?.value}` : t.dueToday}
                      </Badge>
                    </div>
                    <Extended>
                      <div className="mt-1 text-small text-fg-2">
                        {t.todayWhy(i.urgency === 'overdue' ? t.whyOverdue : t.whyToday)}
                        {i.due?.text ? ` · «${i.due.text}»` : ''}
                      </div>
                    </Extended>
                  </li>
                ))}
              </ul>
            )}
          </Section>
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
