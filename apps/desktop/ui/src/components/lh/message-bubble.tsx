import { memo, type ReactNode } from 'react'
import { Extended } from '@/app/mode'
import { cn } from '@/lib/utils'
import type { Privacy } from '@/lib/types'
import { t } from '@/strings'
import { PrivacyBadge } from './privacy-badge'

interface Props {
  role: 'user' | 'assistant'
  children: ReactNode
  /** The answer is still streaming. */
  streaming?: boolean
  /** Shown under assistant messages: time, where it ran, (Extended) model and cost. */
  meta?: { time?: string; privacy?: Privacy; model?: string; tokens?: number; cost?: string }
  error?: string
  className?: string
}

// User messages are a bordered surface on the right; assistant text sits on the page
// (prototypes .msg). `content-visibility` lets long chats skip off-screen layout.
export const MessageBubble = memo(function MessageBubble({ role, children, streaming, meta, error, className }: Props) {
  if (role === 'user') {
    return (
      <div className={cn('flex justify-end [content-visibility:auto]', className)} data-testid="msg-user">
        <div className="ml-[15%] rounded-md border border-line bg-surface px-4 py-2 text-body-lg whitespace-pre-wrap">
          <span className="sr-only">{t.you}: </span>
          {children}
        </div>
      </div>
    )
  }
  return (
    <article
      className={cn('flex flex-col gap-2 text-body-lg [content-visibility:auto]', className)}
      data-testid="msg-assistant"
      aria-busy={streaming || undefined}
    >
      <span className="sr-only">{t.agent}: </span>
      <div className="whitespace-pre-wrap">
        {children}
        {streaming && <span aria-hidden className="ml-0.5 inline-block h-4 w-1.5 animate-pulse bg-fg-2 align-middle" />}
      </div>
      {error && <p className="m-0 text-small text-danger-fg">{error}</p>}
      {meta && (
        <div className="flex flex-wrap items-center gap-4 text-small text-fg-2 tabular">
          {meta.time && <time>{meta.time}</time>}
          {meta.privacy && <PrivacyBadge privacy={meta.privacy} />}
          <Extended>
            {meta.model && <span className="font-mono">{meta.model}</span>}
            {meta.tokens !== undefined && <span>{meta.tokens} ток.</span>}
            {meta.cost && <span>{meta.cost}</span>}
          </Extended>
        </div>
      )}
    </article>
  )
})
