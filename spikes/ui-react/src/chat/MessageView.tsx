import { memo } from 'react'
import { t } from '@/shared/strings'
import type { Decision, Message } from '@/shared/types'
import { ApprovalCard } from './ApprovalCard'
import { ToolCallLine } from './ToolCallLine'

interface Props {
  message: Message
  onDecide: (id: string, d: Decision) => void
}

export const MessageView = memo(function MessageView({ message: m, onDecide }: Props) {
  if (m.role === 'user') {
    return (
      <div className="lh-msg flex justify-end" data-testid="msg-user">
        <div className="max-w-[85%] rounded-lg bg-surface px-3.5 py-2 text-body-lg whitespace-pre-wrap">
          <span className="sr-only">{t.you}: </span>
          {m.parts.map((p) => (p.kind === 'text' ? p.text : null))}
        </div>
      </div>
    )
  }
  return (
    <article className="lh-msg flex flex-col gap-1" data-testid="msg-assistant" aria-busy={m.streaming || undefined}>
      <span className="sr-only">{t.agent}: </span>
      {m.parts.map((p, i) => {
        switch (p.kind) {
          case 'tool':
            return <ToolCallLine key={p.tool.id} tool={p.tool} />
          case 'approval':
            return <ApprovalCard key={p.approval.id} approval={p.approval} onDecide={onDecide} />
          case 'text':
            return (
              <p key={i} className="text-body-lg whitespace-pre-wrap">
                {p.text}
              </p>
            )
        }
      })}
      {m.error && <p className="text-small text-danger-fg">{m.error}</p>}
    </article>
  )
})
