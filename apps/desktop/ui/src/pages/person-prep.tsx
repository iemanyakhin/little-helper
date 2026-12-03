import { useEffect, useState } from 'react'
import { href, navigate } from '@/app/route'
import { ErrorLine } from '@/components/lh/page'
import { Button } from '@/components/ui/button'
import { invoke } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { dateText, meetingText, pe, type PersonPrep } from '@/lib/people'

/**
 * «Подготовиться к встрече» (change people-ux-p1): the next meeting, what is known, what we
 * wait for and the last conversations, collected by the daemon from the user's records; the
 * model only phrases the summary and the topics, and says nothing when it may not see the
 * person (the daemon's `note` explains).
 */
export function PrepCard({ id, name, onClose }: { id: string; name: string; onClose: () => void }) {
  const [prep, setPrep] = useState<PersonPrep | null>(null)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    let live = true
    invoke('person_prepare', { id }).then(
      (p) => live && setPrep(p),
      (e) => live && setError(commandError(e)),
    )
    return () => {
      live = false
    }
  }, [id])
  const titleId = `prep-${id}`
  return (
    <section className="lh-card px-4 py-3" aria-labelledby={titleId} data-testid="person-prep">
      <div className="flex items-start justify-between gap-3">
        <h2 id={titleId} className="t-section m-0">
          {pe.prepTitle(name)}
        </h2>
        <Button variant="ghost" size="sm" onClick={onClose}>
          {pe.prepHide}
        </Button>
      </div>
      {error && <ErrorLine text={error} />}
      {!prep && !error && (
        <p className="m-0 mt-2 text-fg-2" role="status">
          {pe.preparing}
        </p>
      )}
      {prep && (
        <div className="mt-2 flex flex-col gap-3">
          {prep.summary && <p className="m-0 text-body-lg" data-testid="prep-summary">{prep.summary}</p>}
          <div>
            <h3 className="m-0 text-small font-medium text-fg-2">{pe.prepMeeting}</h3>
            <p className="m-0">{prep.meeting ? `${meetingText(prep.meeting.start)} — ${prep.meeting.title}` : pe.prepNoMeeting}</p>
          </div>
          <PrepList title={pe.prepKnown} items={prep.facts.map((f) => ({ key: f.id, text: f.text }))} />
          <PrepList
            title={pe.prepWaiting}
            items={prep.waiting.map((w) => ({ key: w.id, text: w.title, meta: w.due ? (w.due.display ?? w.due.text) : undefined }))}
          />
          <PrepList
            title={pe.prepRecent}
            items={prep.recent.map((x) => ({
              key: x.id,
              text: x.note || (pe.interactionKind[x.kind] ?? x.kind),
              meta: dateText(x.date),
              href: x.source.type === 'chat' ? href({ page: 'chat', threadId: x.source.thread_id, seq: x.source.seq }) : undefined,
            }))}
          />
          {prep.topics.length > 0 && <PrepList title={pe.prepTopics} items={prep.topics.map((x, i) => ({ key: String(i), text: x }))} />}
          <p className="m-0 text-small text-fg-2">{prep.model ? pe.prepByModel(prep.model) : prep.note}</p>
          <div className="btn-row">
            <Button size="sm" onClick={() => void startChat(pe.prepChat(name))}>
              {pe.prepContinue}
            </Button>
          </div>
        </div>
      )}
    </section>
  )
}

function PrepList({ title, items }: { title: string; items: { key: string; text: string; meta?: string; href?: string }[] }) {
  return (
    <div>
      <h3 className="m-0 text-small font-medium text-fg-2">{title}</h3>
      {items.length ? (
        <ul className="m-0 pl-5">
          {items.map((x) => (
            <li key={x.key}>
              {x.href ? (
                <a className="link-btn" href={x.href}>
                  {x.text}
                </a>
              ) : (
                x.text
              )}
              {x.meta && <span className="text-small text-fg-2"> · {x.meta}</span>}
            </li>
          ))}
        </ul>
      ) : (
        <p className="m-0 text-small text-fg-2">{pe.prepNothing}</p>
      )}
    </div>
  )
}

async function startChat(text: string) {
  try {
    const r = await invoke('send_message', { threadId: null, text, model: null })
    navigate({ page: 'chat', threadId: r.thread.id })
  } catch {
    navigate({ page: 'chat' })
  }
}
