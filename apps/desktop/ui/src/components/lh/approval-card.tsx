import { memo, useEffect, useRef, type KeyboardEvent } from 'react'
import { Extended } from '@/app/mode'
import { Button } from '@/components/ui/button'
import { Kbd } from '@/components/ui/kbd'
import { cn } from '@/lib/utils'
import type { Approval, Decision } from '@/lib/types'
import { t } from '@/strings'
import { DiffBlock } from './diff-block'
import { OfficeDiffTable } from './office-diff'

const DONE: Record<Exclude<Approval['status'], 'pending'>, string> = {
  allowed: t.approvalAllowed,
  denied: t.approvalDenied,
  auto: t.approvalAuto,
  'allowed-thread': t.approvalAllowedThread,
  'allowed-project': t.approvalAllowedProject,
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
      className={cn('approval', !pending && 'done')}
    >
      <header className="approval-head">
        <span>
          {a.status === 'pending' ? `✋ ${t.approvalHeading}` : DONE[a.status]}
          {!pending && <span className="font-normal"> · {a.title}</span>}
        </span>
        <span className="text-small font-normal">{a.dest ? `${a.skill} · ${a.dest}` : a.skill}</span>
      </header>
      {!pending ? (
        <h3 id={titleId} className="sr-only">
          {a.title}
        </h3>
      ) : (
      <div className="approval-body">
        <h3 id={titleId}>{a.title}</h3>
        {a.reason && (
          <p className="approval-reason mt-1 mb-0 text-small text-fg-2" data-testid="approval-reason">
            <span className="sr-only">{t.approvalReason}: </span>
            {a.reason}
          </p>
        )}
        {a.quote && <blockquote className="mx-0 mt-1 mb-0 border-l-2 border-accent-subtle-border pl-3 text-body-lg">{a.quote}</blockquote>}
        {a.diff && (
          <div className="mt-2">
            <DiffBlock path={a.path} lines={a.diff} />
          </div>
        )}
        {a.office && <OfficeDiffTable diff={a.office} />}
        {!a.diff && a.details && (
          <pre className="code mt-2 whitespace-pre-wrap">
            <span className="sr-only">{t.approvalCommand}: </span>
            {a.details}
          </pre>
        )}
        {a.reversible !== undefined && <div className="rev">{a.reversible ? `↺ ${a.office ? t.officeReversible : t.approvalReversible}` : t.approvalIrreversible}</div>}
        <Extended>
          {(a.args || a.rule) && (
            <pre className="code mt-3" data-testid="approval-extended">
              {a.rule && `${t.approvalRule}: ${a.rule}\n`}
              <span className="sr-only">{t.approvalRaw}: </span>
              {a.args && `args: ${a.args.replace(/\s*\n\s*/g, ' ')}`}
            </pre>
          )}
        </Extended>
        {pending && (
          <div className="btn-row mt-3">
            <Button
              variant="primary"
              aria-keyshortcuts="Meta+Enter"
              disabled={busy}
              onClick={() => onDecide(a.id, 'allow')}
            >
              {t.approvalAllow} <Kbd aria-hidden className="border-on-accent/40 bg-transparent text-on-accent">⌘⏎</Kbd>
            </Button>
            {a.project ? (
              <Button disabled={busy} title={a.project} onClick={() => onDecide(a.id, 'allow-project')}>
                {t.approvalAllowProject}
              </Button>
            ) : (
              <Button disabled={busy} onClick={() => onDecide(a.id, 'allow-thread')}>
                {t.approvalAllowThread}
              </Button>
            )}
            <Button variant="ghost" aria-keyshortcuts="Escape" disabled={busy} onClick={() => onDecide(a.id, 'deny')}>
              {t.approvalDeny} <Kbd aria-hidden>Esc</Kbd>
            </Button>
          </div>
        )}
      </div>
      )}
    </section>
  )
})
