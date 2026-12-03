import { useCallback, useEffect, useId, useState, type FormEvent } from 'react'
import { href } from '@/app/route'
import { Icon } from '@/components/lh/icons'
import { Empty, ErrorLine, Page, Section, useLoad } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { Textarea } from '@/components/ui/textarea'
import { toast } from '@/components/ui/toast'
import { invoke } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import {
  dateText,
  INTERACTION_KINDS,
  lastContactText,
  meetingText,
  pe,
  PEOPLE_CHANGED_EVENT,
  sortPeople,
  splitList,
  type PeopleProposal,
  type PeopleSort,
  type PersonSummary,
  type ProposedFact,
} from '@/lib/people'
import { listen } from '@/lib/tauri'

/** Run `cb` on every `people-changed` from the daemon (live updates of the screens). */
export function usePeopleChanges(cb: () => void) {
  useEffect(() => listen(PEOPLE_CHANGED_EVENT, () => cb()), [cb])
}

/** One row of the list: name, aliases, last contact, waiting count, next meeting. */
function PersonRow({ p }: { p: PersonSummary }) {
  return (
    <li data-testid="person-row">
      <a href={href({ page: 'person', personId: p.id })} className="lh-card flex items-start gap-3 px-4 py-3 text-fg no-underline hover:bg-hover">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-body font-medium">{p.name}</span>
            {p.private && <Icon name="lock" size={12} className="text-fg-2" role="img" aria-hidden={false} aria-label={pe.privateHint} />}
            {p.kind !== 'person' && <Badge variant="outline">{pe.kind[p.kind] ?? p.kind}</Badge>}
          </div>
          {p.aliases.length > 0 && <p className="m-0 mt-0.5 truncate text-small text-fg-2">{p.aliases.join(', ')}</p>}
        </div>
        <div className="flex shrink-0 flex-col items-end gap-1 text-small">
          {(p.kind === 'person' || p.last_contact) && <span className="tabular text-fg-2">{lastContactText(p)}</span>}
          <span className="flex flex-wrap justify-end gap-1">
            {p.open_waiting > 0 && <Badge variant="warning">{pe.waiting(p.open_waiting)}</Badge>}
            {p.next_meeting && <span className="chip date">{pe.nextMeeting(meetingText(p.next_meeting))}</span>}
          </span>
        </div>
      </a>
    </li>
  )
}

/**
 * «Люди» (spec: desktop-people; change people-ux-p1): the list with search and sort,
 * «Добавить человека», «Записать встречу» on demand, and capture proposals behind one banner;
 * live through `people-changed`. `embedded`: the «Люди» tab of Memory (no page header).
 */
export function PeoplePage({ embedded = false }: { embedded?: boolean }) {
  const [reviewing, setReviewing] = useState(false)
  const [capturing, setCapturing] = useState(false)
  const [q, setQ] = useState('')
  const [kind, setKind] = useState('person')
  const [sort, setSort] = useState<PeopleSort>('stale')
  const [adding, setAdding] = useState(false)
  const list = useLoad(() => invoke('people_list', { kind, q: q.trim() || undefined }), `${kind}\n${q.trim()}`)
  const proposals = useLoad(() => invoke('people_proposals'))
  const reloadList = list.reload
  const reloadProposals = proposals.reload
  const onChange = useCallback(() => {
    reloadList()
    reloadProposals()
  }, [reloadList, reloadProposals])
  usePeopleChanges(onChange)
  const searchId = useId()
  const sortId = useId()
  const kindId = useId()
  const people = list.data ? sortPeople(list.data.people, sort) : []
  const filtered = Boolean(q.trim()) || kind !== 'person'

  const pendingProposals = proposals.data?.proposals.length ?? 0
  const actions = (
    <div className="btn-row">
      <Button variant="primary" onClick={() => setAdding(true)}>
        {pe.add}
      </Button>
      <Button aria-expanded={capturing} onClick={() => setCapturing((c) => !c)}>
        {pe.addInteraction}
      </Button>
    </div>
  )
  const body = (
    <>
      {embedded && <div className="mb-4">{actions}</div>}
      {pendingProposals > 0 && (
        <div className="mb-4 flex flex-wrap items-center gap-3 rounded-md border border-attention-border bg-attention-bg px-3 py-2" role="status" data-testid="people-banner">
          <span className="flex-1">{pe.bannerProposals(pendingProposals)}</span>
          <Button size="sm" aria-expanded={reviewing} onClick={() => setReviewing((r) => !r)}>
            {reviewing ? pe.bannerHide : pe.bannerOpen}
          </Button>
        </div>
      )}
      {capturing && <CaptureBox onProposal={() => {
        reloadProposals()
        setReviewing(true)
      }} />}
      {proposals.error && <ErrorLine text={proposals.error} />}
      {reviewing && proposals.data && proposals.data.proposals.length > 0 && (
        <Section first={!capturing} title={pe.review} lead={pe.reviewLead} data-testid="people-review">
          <ul className="m-0 flex list-none flex-col gap-3 p-0" aria-label={pe.review}>
            {proposals.data.proposals.map((p) => (
              <li key={p.id}>
                <ProposalCard p={p} onDone={onChange} />
              </li>
            ))}
          </ul>
        </Section>
      )}
      <Section title={pe.listTitle}>
        <div className="mb-3 flex flex-wrap items-end gap-3">
          <div className="flex min-w-56 flex-1 flex-col gap-1">
            <label htmlFor={searchId} className="text-small text-fg-2">
              {pe.search}
            </label>
            <Input id={searchId} type="search" placeholder={pe.searchHint} value={q} onChange={(e) => setQ(e.target.value)} />
          </div>
          <div className="flex flex-col gap-1">
            <label htmlFor={kindId} className="text-small text-fg-2">
              {pe.kindFilter}
            </label>
            <NativeSelect id={kindId} value={kind} onChange={(e) => setKind(e.target.value)}>
              {Object.entries(pe.kinds).map(([k, v]) => (
                <option key={k} value={k}>
                  {v}
                </option>
              ))}
            </NativeSelect>
          </div>
          <div className="flex flex-col gap-1">
            <label htmlFor={sortId} className="text-small text-fg-2">
              {pe.sort}
            </label>
            <NativeSelect id={sortId} value={sort} onChange={(e) => setSort(e.target.value as PeopleSort)}>
              <option value="stale">{pe.sortStale}</option>
              <option value="name">{pe.sortName}</option>
            </NativeSelect>
          </div>
        </div>
        {list.error && <ErrorLine text={list.error} />}
        {list.data && !people.length && <Empty>{filtered ? pe.nothingFound : pe.empty}</Empty>}
        {people.length > 0 && (
          <ul className="m-0 flex list-none flex-col gap-2 p-0" aria-label={pe.title}>
            {people.map((p) => (
              <PersonRow key={p.id} p={p} />
            ))}
          </ul>
        )}
      </Section>
      <NewPersonDialog open={adding} onOpenChange={setAdding} />
    </>
  )
  if (embedded) return body
  return (
    <Page wide title={pe.title} lead={pe.lead} actions={actions}>
      {body}
    </Page>
  )
}

/** «Записать встречу»: a phrase → a proposal for review (nothing is stored yet). */
function CaptureBox({ onProposal }: { onProposal: () => void }) {
  const [text, setText] = useState('')
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const id = useId()
  const submit = async (e: FormEvent) => {
    e.preventDefault()
    if (!text.trim() || busy) return
    setBusy(true)
    setProblem(null)
    try {
      await invoke('people_capture', { text: text.trim() })
      setText('')
      onProposal()
    } catch (x) {
      setProblem(commandError(x))
    } finally {
      setBusy(false)
    }
  }
  return (
    <Section first title={pe.capture} lead={pe.captureLead}>
      <form className="flex flex-wrap items-end gap-2" onSubmit={submit}>
        <label htmlFor={id} className="sr-only">
          {pe.captureField}
        </label>
        <Textarea id={id} className="min-w-64 flex-1" placeholder={pe.capturePlaceholder} value={text} onChange={(e) => setText(e.target.value)} />
        <Button type="submit" variant="primary" disabled={busy || !text.trim()}>
          {busy ? pe.capturing : pe.captureBtn}
        </Button>
      </form>
      {problem && <ErrorLine text={problem} />}
    </Section>
  )
}

/** Initial choice: the resolved entity, «new» when the name is unknown, nothing when ambiguous. */
const initialChoice = (p: PeopleProposal['people'][number]) => p.id ?? (p.candidates.length ? '' : 'new')

/**
 * A capture proposal: who (a candidate for an ambiguous name, or a new person), kind, date,
 * note and facts can be edited; «Принять» stores it, «Отклонить» drops it.
 */
export function ProposalCard({ p, onDone }: { p: PeopleProposal; onDone: () => void }) {
  const [choices, setChoices] = useState(() => p.people.map(initialChoice))
  const [kind, setKind] = useState(p.kind)
  const [date, setDate] = useState(p.date)
  const [note, setNote] = useState(p.note)
  const [facts, setFacts] = useState<ProposedFact[]>(p.facts)
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const base = useId()
  const unchosen = choices.some((c) => c === '')
  const nameOf = (i: number) => {
    const c = choices[i]
    const person = p.people[i]
    return person?.candidates.find((x) => x.id === c)?.name ?? person?.name ?? ''
  }

  const accept = async () => {
    if (unchosen) {
      setProblem(pe.needChoice)
      return
    }
    setBusy(true)
    setProblem(null)
    const people = choices.map((c, i) => (c === 'new' ? { name: p.people[i].name } : { id: c, name: nameOf(i) }))
    try {
      await invoke('people_proposal_accept', {
        id: p.id,
        request: {
          people,
          ...(kind !== p.kind ? { kind } : {}),
          ...(date !== p.date ? { date } : {}),
          ...(note !== p.note ? { note } : {}),
          ...(JSON.stringify(facts) !== JSON.stringify(p.facts) ? { facts } : {}),
        },
      })
      toast({ title: pe.accepted, variant: 'success' })
      onDone()
    } catch (x) {
      setProblem(commandError(x))
    } finally {
      setBusy(false)
    }
  }
  const reject = async () => {
    setBusy(true)
    try {
      await invoke('people_proposal_reject', { id: p.id })
      toast({ title: pe.rejected })
      onDone()
    } catch (x) {
      setProblem(commandError(x))
    } finally {
      setBusy(false)
    }
  }

  return (
    <article className="lh-card px-4 py-3" data-testid="people-proposal" aria-label={`${pe.said}: ${p.text}`}>
      <p className="m-0 text-small text-fg-2">
        {pe.said}: <q className="text-fg">{p.text}</q>
      </p>
      {p.warnings?.map((w) => (
        <p key={w} className="m-0 mt-1 text-small text-warning-fg">
          {w}
        </p>
      ))}
      <div className="mt-3 flex flex-col gap-2">
        <span className="text-small text-fg-2">{pe.who}</span>
        {p.people.map((x, i) => {
          const sel = `${base}-who-${i}`
          const options = x.candidates.length ? x.candidates : x.id ? [{ id: x.id, name: x.name }] : []
          return (
            <div key={`${x.name}-${i}`} className="flex flex-wrap items-center gap-2" data-testid="proposal-person">
              <label htmlFor={sel} className="min-w-28 text-body">
                {x.name}
              </label>
              <NativeSelect id={sel} aria-label={pe.chooseWho(x.name)} value={choices[i]} onChange={(e) => setChoices((cs) => cs.map((c, j) => (j === i ? e.target.value : c)))}>
                {choices[i] === '' && <option value="">{pe.choose}</option>}
                {options.map((o) => (
                  <option key={o.id} value={o.id}>
                    {o.name}
                  </option>
                ))}
                <option value="new">{pe.newPerson(x.name)}</option>
              </NativeSelect>
              {x.candidates.length > 1 && <Badge variant="warning">{pe.ambiguous}</Badge>}
              {x.id && !x.candidates.length && <Badge variant="success">{pe.known}</Badge>}
            </div>
          )
        })}
      </div>
      <div className="mt-3 flex flex-wrap items-end gap-3">
        <div className="flex flex-col gap-1">
          <label htmlFor={`${base}-kind`} className="text-small text-fg-2">
            {pe.kindOf}
          </label>
          <NativeSelect id={`${base}-kind`} value={kind} onChange={(e) => setKind(e.target.value)}>
            {INTERACTION_KINDS.map((k) => (
              <option key={k} value={k}>
                {pe.interactionKind[k]}
              </option>
            ))}
          </NativeSelect>
        </div>
        <div className="flex flex-col gap-1">
          <label htmlFor={`${base}-date`} className="text-small text-fg-2">
            {pe.date}
          </label>
          <Input id={`${base}-date`} type="date" className="w-40" value={date} onChange={(e) => setDate(e.target.value)} />
        </div>
        <span className="pb-1.5 text-small text-fg-2">{dateText(date)}</span>
      </div>
      <div className="mt-3 flex flex-col gap-1">
        <label htmlFor={`${base}-note`} className="text-small text-fg-2">
          {pe.note}
        </label>
        <Textarea id={`${base}-note`} value={note} onChange={(e) => setNote(e.target.value)} />
      </div>
      {facts.length > 0 && (
        <fieldset className="m-0 mt-3 border-0 p-0">
          <legend className="mb-1 text-small text-fg-2">{pe.facts}</legend>
          <ul className="m-0 flex list-none flex-col gap-2 p-0">
            {facts.map((f, i) => (
              <li key={i} className="flex items-center gap-2" data-testid="proposal-fact">
                <Input
                  aria-label={pe.factOf(nameOf(f.person))}
                  className="flex-1"
                  value={f.text}
                  onChange={(e) => setFacts((fs) => fs.map((x, j) => (j === i ? { ...x, text: e.target.value } : x)))}
                />
                <Button size="sm" variant="ghost" aria-label={pe.removeFact(f.text)} onClick={() => setFacts((fs) => fs.filter((_, j) => j !== i))}>
                  <Icon name="close" size={12} />
                </Button>
              </li>
            ))}
          </ul>
        </fieldset>
      )}
      {problem && <ErrorLine text={problem} />}
      <div className="mt-3 flex gap-2">
        <Button variant="primary" disabled={busy} onClick={() => void accept()}>
          {pe.accept}
        </Button>
        <Button disabled={busy} onClick={() => void reject()}>
          {pe.reject}
        </Button>
      </div>
    </article>
  )
}

/** «Добавить человека»: name, other names, emails (and the kind). */
function NewPersonDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  const [name, setName] = useState('')
  const [aliases, setAliases] = useState('')
  const [emails, setEmails] = useState('')
  const [kind, setKind] = useState('person')
  const [problem, setProblem] = useState<string | null>(null)
  const base = useId()
  const submit = async (e: FormEvent) => {
    e.preventDefault()
    if (!name.trim()) return
    setProblem(null)
    try {
      const d = await invoke('person_create', {
        request: { name: name.trim(), kind, aliases: splitList(aliases), emails: splitList(emails) },
      })
      toast({ title: pe.created(d.person.name), variant: 'success' })
      setName('')
      setAliases('')
      setEmails('')
      onOpenChange(false)
      window.location.hash = href({ page: 'person', personId: d.person.id })
    } catch (x) {
      setProblem(commandError(x))
    }
  }
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <form onSubmit={submit}>
          <DialogHeader>
            <DialogTitle>{pe.addTitle}</DialogTitle>
            <DialogDescription>{pe.addLead}</DialogDescription>
          </DialogHeader>
          <div className="my-4 flex flex-col gap-3">
            <div className="flex flex-col gap-1">
              <label htmlFor={`${base}-name`} className="text-small text-fg-2">
                {pe.name}
              </label>
              <Input id={`${base}-name`} value={name} onChange={(e) => setName(e.target.value)} autoFocus />
            </div>
            <div className="flex flex-col gap-1">
              <label htmlFor={`${base}-aliases`} className="text-small text-fg-2">
                {pe.aliases}
              </label>
              <Input id={`${base}-aliases`} placeholder={pe.aliasesHint} value={aliases} onChange={(e) => setAliases(e.target.value)} />
            </div>
            <div className="flex flex-col gap-1">
              <label htmlFor={`${base}-emails`} className="text-small text-fg-2">
                {pe.emails}
              </label>
              <Input id={`${base}-emails`} placeholder={pe.emailsHint} value={emails} onChange={(e) => setEmails(e.target.value)} />
            </div>
            <div className="flex flex-col gap-1">
              <label htmlFor={`${base}-kind`} className="text-small text-fg-2">
                {pe.kindField}
              </label>
              <NativeSelect id={`${base}-kind`} value={kind} onChange={(e) => setKind(e.target.value)}>
                {Object.entries(pe.kind).map(([k, v]) => (
                  <option key={k} value={k}>
                    {v}
                  </option>
                ))}
              </NativeSelect>
            </div>
            {problem && <ErrorLine text={problem} />}
          </div>
          <DialogFooter>
            <Button onClick={() => onOpenChange(false)}>{pe.cancel}</Button>
            <Button type="submit" variant="primary" disabled={!name.trim()}>
              {pe.create}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}
