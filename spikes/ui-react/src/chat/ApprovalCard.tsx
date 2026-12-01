import { Hand } from 'lucide-react'
import { memo, useEffect } from 'react'
import { Button } from '@/components/ui/button'
import { t } from '@/shared/strings'
import type { Approval, Decision } from '@/shared/types'
import { DiffBlock } from './DiffBlock'

interface Props {
  approval: Approval
  onDecide: (id: string, d: Decision) => void
}

const DONE: Record<Exclude<Approval['status'], 'pending'>, string> = {
  allowed: t.approvalAllowed,
  denied: t.approvalDenied,
  auto: t.approvalAuto,
}

export const ApprovalCard = memo(function ApprovalCard({ approval: a, onDecide }: Props) {
  const pending = a.status === 'pending'

  useEffect(() => {
    if (!pending) return
    const onKey = (e: KeyboardEvent) => {
      if (document.querySelector('[role="dialog"]')) return
      if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
        e.preventDefault()
        onDecide(a.id, 'allow')
      } else if (e.key === 'Escape') {
        e.preventDefault()
        onDecide(a.id, 'deny')
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [pending, a.id, onDecide])

  if (!pending) {
    return (
      <p className="text-small text-text-2" data-testid="approval-done">
        {DONE[a.status as keyof typeof DONE]} · {a.title}
      </p>
    )
  }

  return (
    <section
      aria-labelledby={`${a.id}-title`}
      className="my-2 flex flex-col gap-3 rounded-md border border-warning-border bg-background p-4 shadow-[var(--lh-shadow-1)]"
      data-testid="approval"
    >
      <header className="flex items-center justify-between gap-3 text-small">
        <span className="flex items-center gap-1.5 font-medium text-warning-fg">
          <Hand className="size-3.5" aria-hidden />
          {t.approvalHeading}
        </span>
        <span className="text-text-2">
          {a.skill} · {a.dest}
        </span>
      </header>
      <h3 id={`${a.id}-title`} className="text-title-sm font-semibold">
        {a.title}
      </h3>
      <DiffBlock path={a.path} lines={a.diff} />
      <p className="text-small text-text-2">{a.reversible ? t.approvalReversible : t.approvalIrreversible}</p>
      <div className="flex flex-wrap items-center gap-2">
        <Button size="sm" onClick={() => onDecide(a.id, 'allow')}>
          {t.approvalAllow}
        </Button>
        <Button size="sm" variant="outline" onClick={() => onDecide(a.id, 'allow-thread')}>
          {t.approvalAllowThread}
        </Button>
        <Button size="sm" variant="ghost" autoFocus={!a.reversible} onClick={() => onDecide(a.id, 'deny')}>
          {t.approvalDeny}
        </Button>
        <span className="ml-auto text-caption text-text-3">{t.approvalKeys}</span>
      </div>
    </section>
  )
})
