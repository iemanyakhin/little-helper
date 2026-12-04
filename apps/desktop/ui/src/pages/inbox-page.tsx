import { useRef, useState } from 'react'
import { useData } from '@/app/data'
import { Extended } from '@/app/mode'
import { Empty, ErrorLine, Page, useLoad } from '@/components/lh/page'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { invoke, type AcceptRequest, type ClarifyEdit, type ClarifyPart, type ClarifySuggestion, type InboxItem } from '@/lib/api'
import { commandError, shortTime } from '@/lib/chat/format'
import { t } from '@/strings'
import { oldestDays } from './today-page'
import { captureText } from '@/lib/capture'
import { VoiceInput } from '@/components/lh/voice-input'
import { insertDictation } from '@/lib/voice'

/** The parts of a suggestion: `parts` of a split card, else the flat fields as one part. */
export const partsOf = (s: ClarifySuggestion): ClarifyPart[] => (s.parts?.length ? s.parts : [s])

/** What the accepted card became, for the resolved line. */
function resolvedText(s: ClarifySuggestion): string {
  const kinds = new Set(partsOf(s).map((p) => p.kind))
  if (kinds.size === 1 && kinds.has('someday')) return t.inboxToSomeday
  if (kinds.size === 1 && kinds.has('reference')) return t.inboxToReference
  if (kinds.size === 1 && kinds.has('waiting')) return t.inboxToWaiting
  return t.inboxToActions
}

/**
 * Inbox (prototype inbox.html): one card per captured item — the raw text, then the agent's
 * proposal (every part of a split card, add-clarify-split) with Accept / Edit / Reject.
 */
export function InboxPage() {
  const { refreshInbox } = useData()
  const { data, setData, error, reload } = useLoad(async () => {
    const [items, cards] = await Promise.all([invoke('inbox_list', { status: 'inbox' }), invoke('inbox_suggestions')])
    return { items, suggestions: Object.fromEntries(cards.map((c) => [c.item.id, c.suggestion])) as Record<string, ClarifySuggestion> }
  })
  const [busy, setBusy] = useState<string | null>(null)
  const [actionError, setActionError] = useState<string | null>(null)
  /** Accepted cards stay as one line until the screen is opened again. */
  const [resolved, setResolved] = useState<Record<string, string>>({})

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
  const reloadCard = async (id: string) => {
    const cards = await invoke('inbox_suggestions')
    const s = cards.find((c) => c.item.id === id)?.suggestion
    setData((d) => {
      if (!d) return d
      const all = { ...d.suggestions }
      if (s) all[id] = s
      else delete all[id]
      return { ...d, suggestions: all }
    })
  }
  const suggest = (id: string) =>
    act(id, async () => {
      const card = await invoke('inbox_clarify', { id })
      setData((d) => d && { ...d, suggestions: { ...d.suggestions, [id]: card.suggestion } })
    })
  const accept = (id: string, request?: AcceptRequest) =>
    act(id, async () => {
      await invoke('inbox_accept', request ? { id, request } : { id })
      const s = data?.suggestions[id]
      setResolved((r) => ({ ...r, [id]: s ? resolvedText(s) : t.inboxToActions }))
      void refreshInbox()
    })
  const reject = (id: string, part?: number) =>
    act(id, async () => {
      await invoke('inbox_reject', part ? { id, part } : { id })
      await reloadCard(id)
    })
  // Batch accept leaves incomplete cards for the user (add-clarify-split).
  const acceptAll = async () => {
    for (const i of data?.items ?? []) {
      const s = data?.suggestions[i.id]
      if (s && !s.incomplete && !resolved[i.id]) await accept(i.id)
    }
  }

  const open = data ? data.items.filter((i) => !resolved[i.id]) : []
  const ready = open.filter((i) => data?.suggestions[i.id] && !data.suggestions[i.id].incomplete).length

  return (
    <Page
      title={t.navInbox}
      lead={data ? (open.length ? `${t.inboxLeft(open.length, data.items.length)} · ${t.todayOldest(oldestDays(open))}` : t.inboxAllDone) : t.inboxLead}
      actions={
        ready > 1 ? (
          <Button disabled={busy !== null} onClick={() => void acceptAll()}>
            {t.inboxAcceptAll}
          </Button>
        ) : undefined
      }
    >
      <CaptureField
        onChange={() => {
          reload()
          void refreshInbox()
        }}
      />
      {(error || actionError) && <ErrorLine text={(error || actionError)!} />}
      {data && !data.items.length && (
        <Empty>
          <b className="mb-1 block text-title font-semibold text-fg">{t.inboxEmpty}</b>
          {t.inboxEmptyText}
        </Empty>
      )}
      {data && data.items.length > 0 && (
        <ul className="stack m-0 list-none p-0" aria-label={t.navInbox}>
          {data.items.map((i) =>
            resolved[i.id] ? (
              <li key={i.id} className="lh-card clarify" data-testid="inbox-resolved">
                <div className="resolved-line">
                  <span className="ok">✓ {resolved[i.id]}</span>
                  <span className="text-fg-2">— {i.text}</span>
                </div>
              </li>
            ) : (
              <Card
                key={i.id}
                item={i}
                s={data.suggestions[i.id]}
                busy={busy === i.id}
                onSuggest={() => void suggest(i.id)}
                onAccept={(r) => void accept(i.id, r)}
                onReject={(part) => void reject(i.id, part)}
              />
            ),
          )}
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
  onAccept: (request?: AcceptRequest) => void
  onReject: (part?: number) => void
}) {
  /** The part being edited (1-based) and its draft. */
  const [editing, setEditing] = useState<{ part: number; edit: ClarifyEdit } | null>(null)
  const parts = s ? partsOf(s) : []
  const split = parts.length > 1

  const startEdit = (n: number) => {
    const p = parts[n - 1]
    setEditing({ part: n, edit: { next_action: p.next_action ?? '', context: p.context ?? '', due: p.due?.text ?? p.due_phrase ?? '' } })
  }
  const saveEdit = () => {
    if (!editing) return
    // only the fields that changed are sent
    const p = parts[editing.part - 1]
    const e = editing.edit
    const edit: ClarifyEdit = {}
    if (e.next_action && e.next_action !== (p.next_action ?? '')) edit.next_action = e.next_action
    if (e.context !== undefined && e.context !== (p.context ?? '')) edit.context = e.context
    if (e.due && e.due !== (p.due?.text ?? p.due_phrase ?? '')) edit.due = e.due
    setEditing(null)
    onAccept(split ? { parts: [{ part: editing.part, edit }] } : { edit })
  }

  return (
    <li className="lh-card clarify" data-testid="inbox-item" aria-label={item.text}>
      <div className="raw">
        <q>{item.text}</q>
        <div className="mt-1 text-small text-fg-2">
          {t.inboxFrom[item.source.channel] ?? item.source.channel} · {shortTime(item.created_at)}
        </div>
      </div>
      {s ? (
        <>
          {parts.map((p, k) => {
            const n = k + 1
            const last = n === parts.length
            const ed = editing?.part === n ? editing : null
            return (
              <div className="proposal" key={k} data-testid="inbox-part" aria-label={split ? t.inboxPart(n, parts.length) : undefined}>
                <div className="mb-1 text-small text-fg-2">
                  {t.inboxProposal} · {p.two_minute ? t.inboxTwoMinutes : (t.clarifyKind[p.kind] ?? p.kind)}
                  {split && ` · ${t.inboxPart(n, parts.length)}`}
                  {split && p.text && <span> · «{p.text}»</span>}
                </div>
                {ed ? (
                  <div className="stack">
                    <Input
                      aria-label={t.inboxEditWhat}
                      value={ed.edit.next_action ?? ''}
                      onChange={(e) => setEditing({ ...ed, edit: { ...ed.edit, next_action: e.target.value } })}
                      onKeyDown={(e) => e.key === 'Enter' && saveEdit()}
                    />
                    <div className="flex flex-wrap items-center gap-2">
                      <Input
                        aria-label={t.actionsContext}
                        className="w-40"
                        placeholder="@компьютер"
                        value={ed.edit.context ?? ''}
                        onChange={(e) => setEditing({ ...ed, edit: { ...ed.edit, context: e.target.value } })}
                      />
                      <Input
                        aria-label={t.inboxDue}
                        className="w-56"
                        placeholder={t.inboxDueHint}
                        value={ed.edit.due ?? ''}
                        onChange={(e) => setEditing({ ...ed, edit: { ...ed.edit, due: e.target.value } })}
                      />
                      <span className="text-small text-fg-2">{t.inboxEditNote}</span>
                    </div>
                  </div>
                ) : (
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="what">{p.next_action ?? p.project ?? p.text ?? item.text}</span>
                    {p.due?.display && (
                      <span className="chip date" title={t.inboxDateByCode}>
                        {p.due.display}
                      </span>
                    )}
                    {p.context && <span className="chip ctx">{p.context}</span>}
                    {p.estimate_min ? <span className="chip ctx">{t.minutes(p.estimate_min)}</span> : null}
                    {p.project && p.next_action && <span className="chip ctx">{t.inboxProject(p.project)}</span>}
                    {p.waiting_on && <span className="chip ctx">{t.inboxWaitingOn(p.waiting_on)}</span>}
                  </div>
                )}
                {(p.warnings ?? []).map((w) => (
                  <div key={w} className="callout mt-2 bg-warning-bg text-small text-warning-fg" role="note">
                    {w}
                  </div>
                ))}
                <Extended>
                  <div className="detail" data-testid="inbox-extended">
                    {[
                      p.reason,
                      p.due ? `«${p.due.text}» → ${p.due.value ?? p.due.question ?? '?'}` : null,
                      k === 0 ? s.model : null,
                    ]
                      .filter(Boolean)
                      .join(' · ')}
                  </div>
                </Extended>
                {(split || last) && (
                  <div className="btn-row mt-3">
                    {ed ? (
                      <>
                        <Button variant="primary" disabled={busy} onClick={saveEdit}>
                          {split ? t.inboxSaveAndAcceptAll : t.inboxSaveAndAccept}
                        </Button>
                        <Button disabled={busy} onClick={() => setEditing(null)}>
                          {t.cancel}
                        </Button>
                      </>
                    ) : (
                      <>
                        {last && (
                          <Button variant="primary" disabled={busy} onClick={() => onAccept()}>
                            {split ? t.inboxAcceptParts(parts.length) : t.inboxAccept}
                          </Button>
                        )}
                        <Button disabled={busy} onClick={() => startEdit(n)} aria-label={split ? `${t.inboxEdit}: ${t.inboxPart(n, parts.length)}` : undefined}>
                          {t.inboxEdit}
                        </Button>
                        {split ? (
                          <Button variant="ghost" disabled={busy} onClick={() => onReject(n)}>
                            {t.inboxRejectPart}
                          </Button>
                        ) : (
                          <Button variant="ghost" disabled={busy} onClick={() => onReject()}>
                            {t.inboxReject}
                          </Button>
                        )}
                        {last && split && (
                          <Button variant="ghost" disabled={busy} onClick={() => onReject()}>
                            {t.inboxReject}
                          </Button>
                        )}
                      </>
                    )}
                  </div>
                )}
              </div>
            )
          })}
          {s.incomplete && (
            <div className="proposal pt-0" role="note" data-testid="inbox-incomplete">
              <div className="callout bg-warning-bg text-small text-warning-fg">
                <b className="font-medium">{t.inboxIncomplete}</b>
                {(split ? (s.warnings ?? []) : [])
                  .filter((w) => !/^part \d+:/.test(w))
                  .map((w) => (
                    <div key={w}>{w}</div>
                  ))}
              </div>
            </div>
          )}
        </>
      ) : (
        <div className="proposal">
          <Button disabled={busy} onClick={onSuggest}>
            {busy ? t.inboxSuggesting : t.inboxSuggest}
          </Button>
        </div>
      )}
    </li>
  )
}

/**
 * «Записать мысль…» (change quick-capture-field): one line at the top of the Inbox; Enter
 * stores the text as is, the toast offers «Открыть» and «Отменить». Dictated into the empty
 * field, the thought is stored at once with the same toast (change simplify-voice-ux).
 */
export function CaptureField({ onChange }: { onChange: () => void }) {
  const [text, setText] = useState('')
  const [busy, setBusy] = useState(false)
  const field = useRef<HTMLInputElement>(null)
  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!text.trim() || busy) return
    setBusy(true)
    const it = await captureText(text, onChange)
    setBusy(false)
    if (it) setText('')
  }
  return (
    <form className="mb-4 flex items-center gap-2" onSubmit={(e) => void submit(e)} data-testid="capture-field">
      <Input
        ref={field}
        className="flex-1"
        aria-label={t.captureField}
        aria-description={t.captureHint}
        placeholder={t.captureField}
        value={text}
        onChange={(e) => setText(e.target.value)}
      />
      <VoiceInput
        field={field}
        className="drop-down"
        onText={(said) => {
          // an empty field: the thought is saved at once, the toast offers «Отменить»
          // (change simplify-voice-ux); otherwise the words join what is typed
          if (!text.trim()) {
            void captureText(said, onChange)
            return
          }
          const el = field.current
          const r = insertDictation(text, el?.selectionStart ?? text.length, said)
          setText(r.value)
          requestAnimationFrame(() => {
            el?.focus()
            el?.setSelectionRange(r.caret, r.caret)
          })
        }}
      />
      <Button type="submit" disabled={busy || !text.trim()}>
        {t.captureBtn}
      </Button>
    </form>
  )
}
