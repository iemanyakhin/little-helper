import { Hand } from 'lucide-react'
import { memo, useEffect, useRef, type KeyboardEvent } from 'react'
import { Extended } from '@/app/mode'
import { Button } from '@/components/ui/button'
import { Kbd } from '@/components/ui/kbd'
import { cn } from '@/lib/utils'
import type { Approval, Decision } from '@/lib/types'
import { t } from '@/strings'
import { DiffBlock } from './diff-block'

const DONE: Record<Exclude<Approval['status'], 'pending'>, string> = {
  allowed: t.approvalAllowed,
  denied: t.approvalDenied,
  auto: t.approvalAuto,
  'allowed-thread': t.approvalAllowedThread,
  cancelled: t.approvalCancelled,
}

interface Props {
  approval: Approval
  onDecide: (id: string, d: Decision) => void
  /** Focus the card when it appears (the newest pending card in a chat). */
  autoFocus?: boolean
  /** A decision was sent and the answer is awaited: buttons are disabled. */
  busy?: boolean
}

// What will happen + three buttons, the same in both modes (approvals cannot be hidden
// by the mode, ui-research §5 rule 4). Extended adds raw arguments and the rule.
// Keys work while focus is inside the card, so two pending cards never both react.
export const ApprovalCard = memo(function ApprovalCard({ approval: a, onDecide, autoFocus, busy = false }: Props) {
  const pending = a.status === 'pending'
  const titleId = `${a.id}-title`
  const ref = useRef<HTMLElement>(null)

  // React's autoFocus only works on form controls; focus the card itself.
  useEffect(() => {
    if (pending && autoFocus) ref.current?.focus()
  }, [pending, autoFocus])

  const onKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    if (!pending || busy) return
    if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
      e.preventDefault()
      onDecide(a.id, 'allow')
    } else if (e.key === 'Escape') {
      e.preventDefault()
      e.stopPropagation()
      onDecide(a.id, 'deny')
    }
  }

  return (
    <section
      role="group"
      aria-labelledby={titleId}
      ref={ref}
      tabIndex={pending ? -1 : undefined}
      onKeyDown={onKeyDown}
      data-testid="approval"
      data-status={a.status}
      className={cn(
        'overflow-hidden rounded-md border bg-surface text-body',
        pending ? 'border-attention-border' : 'border-line',
      )}
    >
      <header
        className={cn(
          'flex items-center justify-between gap-3 px-4 py-1 font-medium',
          pending ? 'bg-attention-bg text-attention-fg' : 'bg-hover text-fg-2',
        )}
      >
        <span className="inline-flex items-center gap-2">
          <Hand className="size-3.5" aria-hidden />
          {a.status === 'pending' ? t.approvalHeading : DONE[a.status]}
        </span>
        <span className="text-small font-normal">{a.dest ? `${a.skill} · ${a.dest}` : a.skill}</span>
      </header>
      <div className="flex flex-col gap-3 p-4">
        <h3 id={titleId} className="m-0 text-body-lg font-semibold">
          {a.title}
        </h3>
        {a.quote && (
          <blockquote className="m-0 border-l-2 border-accent-subtle-border pl-3 text-body-lg">{a.quote}</blockquote>
        )}
        {a.diff && <DiffBlock path={a.path} lines={a.diff} />}
        {!a.diff && a.details && (
          <pre className="m-0 overflow-auto rounded-sm bg-inset p-2 font-mono text-small whitespace-pre-wrap">
            <span className="sr-only">{t.approvalCommand}: </span>
            {a.details}
          </pre>
        )}
        {a.reversible !== undefined && (
          <p className="m-0 text-fg-2">{a.reversible ? t.approvalReversible : t.approvalIrreversible}</p>
        )}
        <Extended>
          {(a.args || a.rule) && (
            <div className="flex flex-col gap-1" data-testid="approval-extended">
              {a.rule && (
                <p className="m-0 text-small text-fg-2">
                  {t.approvalRule}: <span className="font-mono">{a.rule}</span>
                </p>
              )}
              {a.args && (
                <pre className="m-0 overflow-auto rounded-sm bg-inset p-2 font-mono text-small">
                  <span className="sr-only">{t.approvalRaw}: </span>
                  {a.args}
                </pre>
              )}
            </div>
          )}
        </Extended>
        {pending && (
          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="primary"
              aria-keyshortcuts="Meta+Enter"
              disabled={busy}
              onClick={() => onDecide(a.id, 'allow')}
            >
              {t.approvalAllow} <Kbd aria-hidden className="border-on-accent/40 bg-transparent text-on-accent">⌘↩</Kbd>
            </Button>
            <Button disabled={busy} onClick={() => onDecide(a.id, 'allow-thread')}>
              {t.approvalAllowThread}
            </Button>
            <Button variant="ghost" disabled={busy} onClick={() => onDecide(a.id, 'deny')}>
              {t.approvalDeny}
            </Button>
            <span className="ml-auto text-small text-fg-2">{t.approvalKeys}</span>
          </div>
        )}
      </div>
    </section>
  )
})
