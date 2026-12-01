import { useState } from 'react'
import { Extended } from '@/app/mode'
import { Empty, ErrorLine, Page, useLoad } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { invoke, type ClarifySuggestion, type InboxItem } from '@/lib/api'
import { commandError, shortTime } from '@/lib/chat/format'
import { t } from '@/strings'

/** Inbox: captured items with the agent's clarify suggestion; accept, reject or ask. */
export function InboxPage() {
  const { data, setData, error } = useLoad(async () => {
    const [items, cards] = await Promise.all([invoke('inbox_list', { status: 'inbox' }), invoke('inbox_suggestions')])
    return { items, suggestions: Object.fromEntries(cards.map((c) => [c.item.id, c.suggestion])) as Record<string, ClarifySuggestion> }
  })
  const [busy, setBusy] = useState<string | null>(null)
  const [actionError, setActionError] = useState<string | null>(null)

  const act = async (id: string, f: () => Promise<void>) => {
    setBusy(id)
    setActionError(null)
    try {
      await f()
    } catch (e) {
      setActionError(commandError(e))
    } finally {
      setBusy(null)
    }
  }
  const remove = (id: string) => setData((d) => d && { ...d, items: d.items.filter((i) => i.id !== id) })
  const suggest = (id: string) =>
    act(id, async () => {
      const card = await invoke('inbox_clarify', { id })
      setData((d) => d && { ...d, suggestions: { ...d.suggestions, [id]: card.suggestion } })
    })
  const accept = (id: string) =>
    act(id, async () => {
      await invoke('inbox_accept', { id })
      remove(id)
    })
  const reject = (id: string) =>
    act(id, async () => {
      await invoke('inbox_reject', { id })
      setData((d) => {
        if (!d) return d
        const s = { ...d.suggestions }
        delete s[id]
        return { ...d, suggestions: s }
      })
    })

  return (
    <Page title={t.navInbox} lead={t.inboxLead}>
      {(error || actionError) && <ErrorLine text={(error || actionError)!} />}
      {data && !data.items.length && (
        <Empty>
          <b className="font-medium">{t.inboxEmpty}</b>
          <br />
          {t.inboxEmptyText}
        </Empty>
      )}
      {data && data.items.length > 0 && (
        <ul className="m-0 flex list-none flex-col gap-3 p-0" aria-label={t.navInbox}>
          {data.items.map((i) => (
            <Card
              key={i.id}
              item={i}
              s={data.suggestions[i.id]}
              busy={busy === i.id}
              onSuggest={() => void suggest(i.id)}
              onAccept={() => void accept(i.id)}
              onReject={() => void reject(i.id)}
            />
          ))}
        </ul>
      )}
    </Page>
  )
}

function Card({
  item,
  s,
  busy,
  onSuggest,
  onAccept,
  onReject,
}: {
  item: InboxItem
  s?: ClarifySuggestion
  busy: boolean
  onSuggest: () => void
  onAccept: () => void
  onReject: () => void
}) {
  return (
    <li className="rounded-md border border-line bg-surface p-4" data-testid="inbox-item" aria-label={item.text}>
      <q className="text-body-lg">{item.text}</q>
      <div className="mt-1 text-small text-fg-2">
        {t.inboxFrom[item.source.channel] ?? item.source.channel} · {shortTime(item.created_at)}
      </div>
      {s ? (
        <div className="mt-3 border-t border-line pt-3">
          <div className="text-small text-fg-2">{t.inboxProposal}</div>
          <div className="mt-1 flex flex-wrap items-center gap-2">
            <Badge variant="info">{t.clarifyKind[s.kind] ?? s.kind}</Badge>
            <b className="font-medium">{s.next_action ?? s.project ?? item.text}</b>
            {s.context && <Badge variant="outline">{s.context}</Badge>}
            {s.due?.display && <Badge variant="outline">{s.due.display}</Badge>}
          </div>
          <Extended>
            <dl className="mt-2 mb-0 grid grid-cols-[auto_1fr] gap-x-3 text-small" data-testid="inbox-extended">
              <dt className="text-fg-2">{t.inboxModel}</dt>
              <dd className="m-0 font-mono">{s.model}</dd>
              {s.reason && (
                <>
                  <dt className="text-fg-2">{t.inboxReason}</dt>
                  <dd className="m-0">{s.reason}</dd>
                </>
              )}
              {s.due && (
                <>
                  <dt className="text-fg-2">{t.inboxDue}</dt>
                  <dd className="m-0 font-mono">
                    «{s.due.text}» → {s.due.value ?? s.due.question ?? '?'}
                  </dd>
                </>
              )}
            </dl>
          </Extended>
          <div className="mt-3 flex gap-2">
            <Button variant="primary" size="sm" disabled={busy} onClick={onAccept}>
              {t.inboxAccept}
            </Button>
            <Button size="sm" disabled={busy} onClick={onReject}>
              {t.inboxReject}
            </Button>
          </div>
        </div>
      ) : (
        <div className="mt-3">
          <Button size="sm" disabled={busy} onClick={onSuggest}>
            {busy ? t.inboxSuggesting : t.inboxSuggest}
          </Button>
        </div>
      )}
    </li>
  )
}
