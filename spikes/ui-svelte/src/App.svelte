<script lang="ts">
  import Search from '@lucide/svelte/icons/search'
  import { Chat } from './chat/chat.svelte'
  import Composer from './chat/Composer.svelte'
  import MessageList from './chat/MessageList.svelte'
  import CommandPalette from './palette/CommandPalette.svelte'
  import { installBench } from './shared/bench'
  import { t } from './shared/strings'
  import type { Command } from './shared/types'

  let { tokenMs }: { tokenMs?: number } = $props()

  // svelte-ignore state_referenced_locally
  const chat = new Chat(tokenMs)
  let paletteOpen = $state(false)
  let status = $state('')

  installBench({
    send: chat.send,
    seed: chat.seed,
    clear: chat.clear,
    isStreaming: chat.isStreaming,
    count: () => document.querySelectorAll('.lh-msg').length,
  })

  function onKey(e: KeyboardEvent) {
    if (e.key.toLowerCase() === 'k' && (e.metaKey || e.ctrlKey)) {
      e.preventDefault()
      paletteOpen = !paletteOpen
    } else if (e.key === 'Escape' && chat.streaming && !chat.pendingApproval && !paletteOpen) {
      chat.stop()
    }
  }

  function run(cmd: Command) {
    if (cmd.id === 'new.chat') chat.clear()
    else if (cmd.id === 'chat.stop') chat.stop()
    else if (cmd.id === 'chat.seed') chat.seed(1000)
    status = t.ran(cmd.title)
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="flex h-full flex-col">
  <header class="flex h-11 shrink-0 items-center gap-3 border-b border-border bg-sidebar px-4">
    <h1 class="text-title-sm font-semibold">{t.chatTitle}</h1>
    <span class="text-small text-text-3 tabular">{t.messages(chat.messages.length)}</span>
    <button
      type="button"
      onclick={() => (paletteOpen = true)}
      class="ml-auto flex h-7 w-64 items-center gap-2 rounded-sm border border-border bg-background px-2 text-small text-text-3 hover:bg-hover"
    >
      <Search class="size-3.5" aria-hidden="true" />
      {t.searchHint}
      <kbd class="ml-auto font-sans">⌘K</kbd>
    </button>
    <span class="flex items-center gap-1.5 text-small text-text-2">
      <span class="size-2 rounded-full bg-success-fg" aria-hidden="true"></span>
      {t.privacyLocal}
    </span>
  </header>
  <main class="flex min-h-0 flex-1 flex-col">
    <MessageList messages={chat.messages} onDecide={chat.decide} />
    <Composer streaming={chat.streaming} onSend={chat.send} onStop={chat.stop} />
  </main>
  <p role="status" class="sr-only" data-testid="status">{status}</p>
  <CommandPalette bind:open={paletteOpen} onRun={run} />
</div>
