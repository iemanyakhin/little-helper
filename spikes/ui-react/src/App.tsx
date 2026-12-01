import { Search } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { Composer } from '@/chat/Composer'
import { MessageList } from '@/chat/MessageList'
import { useChat } from '@/chat/useChat'
import { CommandPalette } from '@/palette/CommandPalette'
import { installBench } from '@/shared/bench'
import { t } from '@/shared/strings'
import type { Command } from '@/shared/types'

export default function App({ tokenMs }: { tokenMs?: number }) {
  const chat = useChat({ tokenMs })
  const [paletteOpen, setPaletteOpen] = useState(false)
  const [status, setStatus] = useState('')

  useEffect(() => {
    installBench({
      send: chat.send,
      seed: chat.seed,
      clear: chat.clear,
      isStreaming: chat.isStreaming,
      count: () => document.querySelectorAll('.lh-msg').length,
    })
  }, [chat.send, chat.seed, chat.clear, chat.isStreaming])

  // `chat` is a new object every render; read the latest values through a ref
  // so the listener is attached once instead of on every streamed token.
  const latest = useRef({ chat, paletteOpen })
  latest.current = { chat, paletteOpen }
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const { chat, paletteOpen } = latest.current
      if (e.key.toLowerCase() === 'k' && (e.metaKey || e.ctrlKey)) {
        e.preventDefault()
        setPaletteOpen((o) => !o)
      } else if (e.key === 'Escape' && chat.streaming && !chat.pendingApproval && !paletteOpen) {
        chat.stop()
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  const run = (cmd: Command) => {
    if (cmd.id === 'new.chat') chat.clear()
    else if (cmd.id === 'chat.stop') chat.stop()
    else if (cmd.id === 'chat.seed') chat.seed(1000)
    setStatus(t.ran(cmd.title))
  }

  return (
    <div className="flex h-full flex-col">
      <header className="flex h-11 shrink-0 items-center gap-3 border-b border-border bg-sidebar px-4">
        <h1 className="text-title-sm font-semibold">{t.chatTitle}</h1>
        <span className="text-small text-text-3 tabular">{t.messages(chat.messages.length)}</span>
        <button
          type="button"
          onClick={() => setPaletteOpen(true)}
          className="ml-auto flex h-7 w-64 items-center gap-2 rounded-sm border border-border bg-background px-2 text-small text-text-3 hover:bg-hover"
        >
          <Search className="size-3.5" aria-hidden />
          {t.searchHint}
          <kbd className="ml-auto font-sans">⌘K</kbd>
        </button>
        <span className="flex items-center gap-1.5 text-small text-text-2">
          <span className="size-2 rounded-full bg-success-fg" aria-hidden />
          {t.privacyLocal}
        </span>
      </header>
      <main className="flex min-h-0 flex-1 flex-col">
        <MessageList messages={chat.messages} onDecide={chat.decide} />
        <Composer streaming={chat.streaming} onSend={chat.send} onStop={chat.stop} />
      </main>
      <p role="status" className="sr-only" data-testid="status">
        {status}
      </p>
      <CommandPalette open={paletteOpen} onOpenChange={setPaletteOpen} onRun={run} />
    </div>
  )
}
