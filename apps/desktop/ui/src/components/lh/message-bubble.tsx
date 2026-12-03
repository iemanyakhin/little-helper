import { memo, type ReactNode } from 'react'
import { Extended } from '@/app/mode'
import { Markdown } from '@/lib/chat/markdown'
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
  /** Rendered after the text inside the message (activity line, meta line, used facts). */
  before?: ReactNode
  after?: ReactNode
  error?: string
  className?: string
}

// prototypes .msg: user messages are a bordered surface indented 15 % from the left; the
// answer sits on the page in 15 px text. `content-visibility` lets long chats skip off-screen
// layout. A string answer is rendered as a small Markdown subset.
export const MessageBubble = memo(function MessageBubble({
  role,
  children,
  streaming,
  meta,
  before,
  after,
  error,
  className,
}: Props) {
  if (role === 'user') {
    return (
      <div className={cn('msg user [content-visibility:auto]', className)} data-testid="msg-user">
        <span className="sr-only">{t.you}: </span>
        {children}
      </div>
    )
  }
  const caret = streaming ? <span aria-hidden className="ml-0.5 inline-block h-4 w-1.5 animate-pulse bg-fg-2 align-middle" /> : null
  return (
    <article
      className={cn('msg [content-visibility:auto]', className)}
      data-testid="msg-assistant"
      aria-busy={streaming || undefined}
    >
      <span className="sr-only">{t.agent}: </span>
      {before}
      {typeof children === 'string' ? (
        <Markdown text={children} tail={caret} streaming={streaming} />
      ) : (
        <div className="whitespace-pre-wrap">
          {children}
          {caret}
        </div>
      )}
      {error && <p className="m-0 text-small text-danger-fg">{error}</p>}
      {meta && (
        <div className="msg-meta">
          {meta.time && <time>{meta.time}</time>}
          {meta.privacy && <PrivacyBadge privacy={meta.privacy} />}
          <Extended>
            {meta.model && <span>{meta.model}</span>}
            {meta.tokens !== undefined && <span>{meta.tokens} ток.</span>}
            {meta.cost && <span>{meta.cost}</span>}
          </Extended>
        </div>
      )}
      {after}
    </article>
  )
})
