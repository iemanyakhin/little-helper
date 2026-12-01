<script lang="ts">
  import { t } from '../shared/strings'
  import type { Decision, Message } from '../shared/types'
  import ApprovalCard from './ApprovalCard.svelte'
  import ToolCallLine from './ToolCallLine.svelte'

  let { message: m, onDecide }: { message: Message; onDecide: (id: string, d: Decision) => void } = $props()
</script>

{#if m.role === 'user'}
  <div class="lh-msg flex justify-end" data-testid="msg-user">
    <div class="max-w-[85%] rounded-lg bg-surface px-3.5 py-2 text-body-lg whitespace-pre-wrap">
      <span class="sr-only">{t.you}: </span>{#each m.parts as p, i (i)}{#if p.kind === 'text'}{p.text}{/if}{/each}
    </div>
  </div>
{:else}
  <article class="lh-msg flex flex-col gap-1" data-testid="msg-assistant" aria-busy={m.streaming || undefined}>
    <span class="sr-only">{t.agent}: </span>
    {#each m.parts as p, i (i)}
      {#if p.kind === 'tool'}
        <ToolCallLine tool={p.tool} />
      {:else if p.kind === 'approval'}
        <ApprovalCard approval={p.approval} {onDecide} />
      {:else}
        <p class="text-body-lg whitespace-pre-wrap">{p.text}</p>
      {/if}
    {/each}
    {#if m.error}<p class="text-small text-danger-fg">{m.error}</p>{/if}
  </article>
{/if}
