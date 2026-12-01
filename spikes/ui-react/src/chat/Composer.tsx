import { ArrowUp, Square } from 'lucide-react'
import { useState, type KeyboardEvent } from 'react'
import { Button } from '@/components/ui/button'
import { t } from '@/shared/strings'

interface Props {
  streaming: boolean
  onSend: (text: string) => void
  onStop: () => void
}

export function Composer({ streaming, onSend, onStop }: Props) {
  const [text, setText] = useState('')

  const submit = () => {
    if (streaming || !text.trim()) return
    onSend(text.trim())
    setText('')
  }

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
      e.preventDefault()
      submit()
    }
  }

  return (
    <form
      className="mx-auto mb-4 flex w-full max-w-[760px] items-end gap-2 rounded-lg border border-input bg-background px-3 py-2 focus-within:outline-2 focus-within:outline-ring"
      onSubmit={(e) => {
        e.preventDefault()
        submit()
      }}
    >
      <textarea
        aria-label={t.composerPlaceholder}
        placeholder={t.composerPlaceholder}
        rows={1}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={onKeyDown}
        className="max-h-40 min-h-7 flex-1 resize-none bg-transparent py-1 text-body-lg outline-none [field-sizing:content] placeholder:text-text-3"
      />
      {streaming ? (
        <Button type="button" size="icon-sm" variant="secondary" onClick={onStop} aria-label={t.stop}>
          <Square className="size-3.5" fill="currentColor" />
        </Button>
      ) : (
        <Button type="submit" size="icon-sm" disabled={!text.trim()} aria-label={t.send}>
          <ArrowUp />
        </Button>
      )}
    </form>
  )
}
