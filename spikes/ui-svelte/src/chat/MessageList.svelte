<script lang="ts">
  import { tick } from 'svelte'
  import { Button } from '$lib/components/ui/button/index.js'
  import { t } from '../shared/strings'
  import type { Decision, Message } from '../shared/types'
  import MessageView from './MessageView.svelte'

  let { messages, onDecide }: { messages: Message[]; onDecide: (id: string, d: Decision) => void } = $props()

  const NEAR_BOTTOM = 48
  let scroller: HTMLDivElement | undefined = $state()
  let atBottom = true
  let hasNew = $state(false)

  // Autoscroll only when the user is already at the bottom (§6.6). Track the
  // streaming text so this runs on every token, not only on new messages.
  $effect.pre(() => {
    const last = messages[messages.length - 1]
    void messages.length
    void last?.parts.map((p) => (p.kind === 'text' ? p.text.length : p.kind))
    tick().then(() => {
      if (!scroller) return
      if (atBottom) scroller.scrollTop = scroller.scrollHeight
      else hasNew = true
    })
  })

  function onScroll() {
    if (!scroller) return
    atBottom = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < NEAR_BOTTOM
    if (atBottom) hasNew = false
  }

  function toBottom() {
    if (scroller) scroller.scrollTop = scroller.scrollHeight
  }
</script>

<div class="relative min-h-0 flex-1">
  <div bind:this={scroller} onscroll={onScroll} class="h-full overflow-y-auto" data-testid="scroller">
    <div role="log" aria-live="polite" class="mx-auto flex max-w-[760px] flex-col gap-5 px-6 py-6">
      {#if messages.length === 0}
        <div class="py-24 text-center">
          <p class="text-title font-semibold">{t.emptyTitle}</p>
          <p class="mt-1 text-text-2">{t.emptyHint}</p>
        </div>
      {/if}
      {#each messages as m (m.id)}
        <MessageView message={m} {onDecide} />
      {/each}
    </div>
  </div>
  {#if hasNew}
    <Button
      size="sm"
      variant="outline"
      class="absolute bottom-3 left-1/2 -translate-x-1/2 rounded-full shadow-[var(--lh-shadow-1)]"
      onclick={toBottom}
    >
      {t.newBelow}
    </Button>
  {/if}
</div>
