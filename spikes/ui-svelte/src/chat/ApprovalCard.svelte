<script lang="ts">
  import Hand from '@lucide/svelte/icons/hand'
  import { Button } from '$lib/components/ui/button/index.js'
  import { t } from '../shared/strings'
  import type { Approval, Decision } from '../shared/types'
  import DiffBlock from './DiffBlock.svelte'

  let { approval: a, onDecide }: { approval: Approval; onDecide: (id: string, d: Decision) => void } = $props()

  const DONE = { allowed: t.approvalAllowed, denied: t.approvalDenied, auto: t.approvalAuto } as const
  let pending = $derived(a.status === 'pending')

  function onKey(e: KeyboardEvent) {
    if (!pending || document.querySelector('[role="dialog"]')) return
    if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
      e.preventDefault()
      onDecide(a.id, 'allow')
    } else if (e.key === 'Escape') {
      e.preventDefault()
      onDecide(a.id, 'deny')
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#if a.status !== 'pending'}
  <p class="text-small text-text-2" data-testid="approval-done">{DONE[a.status]} · {a.title}</p>
{:else}
  <section
    aria-labelledby={`${a.id}-title`}
    class="my-2 flex flex-col gap-3 rounded-md border border-warning-border bg-background p-4 shadow-[var(--lh-shadow-1)]"
    data-testid="approval"
  >
    <header class="flex items-center justify-between gap-3 text-small">
      <span class="flex items-center gap-1.5 font-medium text-warning-fg">
        <Hand class="size-3.5" aria-hidden="true" />
        {t.approvalHeading}
      </span>
      <span class="text-text-2">{a.skill} · {a.dest}</span>
    </header>
    <h3 id={`${a.id}-title`} class="text-title-sm font-semibold">{a.title}</h3>
    <DiffBlock path={a.path} lines={a.diff} />
    <p class="text-small text-text-2">{a.reversible ? t.approvalReversible : t.approvalIrreversible}</p>
    <div class="flex flex-wrap items-center gap-2">
      <Button size="sm" onclick={() => onDecide(a.id, 'allow')}>{t.approvalAllow}</Button>
      <Button size="sm" variant="outline" onclick={() => onDecide(a.id, 'allow-thread')}>{t.approvalAllowThread}</Button>
      <!-- svelte-ignore a11y_autofocus -->
      <Button size="sm" variant="ghost" autofocus={!a.reversible} onclick={() => onDecide(a.id, 'deny')}>
        {t.approvalDeny}
      </Button>
      <span class="ml-auto text-caption text-text-3">{t.approvalKeys}</span>
    </div>
  </section>
{/if}
