import { useLayoutEffect, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { t } from '@/shared/strings'
import type { Decision, Message } from '@/shared/types'
import { MessageView } from './MessageView'

interface Props {
  messages: Message[]
  onDecide: (id: string, d: Decision) => void
}

const NEAR_BOTTOM = 48

export function MessageList({ messages, onDecide }: Props) {
  const scroller = useRef<HTMLDivElement>(null)
  const atBottom = useRef(true)
  const [hasNew, setHasNew] = useState(false)

  // Autoscroll only when the user is already at the bottom (§6.6).
  useLayoutEffect(() => {
    const el = scroller.current
    if (!el) return
    if (atBottom.current) el.scrollTop = el.scrollHeight
    else setHasNew(true)
  }, [messages])

  const onScroll = () => {
    const el = scroller.current
    if (!el) return
    atBottom.current = el.scrollHeight - el.scrollTop - el.clientHeight < NEAR_BOTTOM
    if (atBottom.current) setHasNew(false)
  }

  const toBottom = () => {
    const el = scroller.current
    if (el) el.scrollTop = el.scrollHeight
  }

  return (
    <div className="relative min-h-0 flex-1">
      <div ref={scroller} onScroll={onScroll} className="h-full overflow-y-auto" data-testid="scroller">
        <div role="log" aria-live="polite" className="mx-auto flex max-w-[760px] flex-col gap-5 px-6 py-6">
          {messages.length === 0 && (
            <div className="py-24 text-center">
              <p className="text-title font-semibold">{t.emptyTitle}</p>
              <p className="mt-1 text-text-2">{t.emptyHint}</p>
            </div>
          )}
          {messages.map((m) => (
            <MessageView key={m.id} message={m} onDecide={onDecide} />
          ))}
        </div>
      </div>
      {hasNew && (
        <Button
          size="sm"
          variant="outline"
          className="absolute bottom-3 left-1/2 -translate-x-1/2 rounded-full shadow-[var(--lh-shadow-1)]"
          onClick={toBottom}
        >
          {t.newBelow}
        </Button>
      )}
    </div>
  )
}
