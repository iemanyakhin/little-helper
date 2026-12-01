<script lang="ts">
  import ArrowUp from '@lucide/svelte/icons/arrow-up'
  import Square from '@lucide/svelte/icons/square'
  import { Button } from '$lib/components/ui/button/index.js'
  import { t } from '../shared/strings'

  let { streaming, onSend, onStop }: { streaming: boolean; onSend: (text: string) => void; onStop: () => void } =
    $props()
  let text = $state('')

  function submit() {
    if (streaming || !text.trim()) return
    onSend(text.trim())
    text = ''
  }

  function onKeyDown(e: KeyboardEvent) {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault()
      submit()
    }
  }
</script>

<form
  class="mx-auto mb-4 flex w-full max-w-[760px] items-end gap-2 rounded-lg border border-input bg-background px-3 py-2 focus-within:outline-2 focus-within:outline-ring"
  onsubmit={(e) => {
    e.preventDefault()
    submit()
  }}
>
  <textarea
    aria-label={t.composerPlaceholder}
    placeholder={t.composerPlaceholder}
    rows="1"
    bind:value={text}
    onkeydown={onKeyDown}
    class="max-h-40 min-h-7 flex-1 resize-none bg-transparent py-1 text-body-lg outline-none [field-sizing:content] placeholder:text-text-3"
  ></textarea>
  {#if streaming}
    <Button type="button" size="icon-sm" variant="secondary" onclick={onStop} aria-label={t.stop}>
      <Square class="size-3.5" fill="currentColor" />
    </Button>
  {:else}
    <Button type="submit" size="icon-sm" disabled={!text.trim()} aria-label={t.send}>
      <ArrowUp />
    </Button>
  {/if}
</form>
