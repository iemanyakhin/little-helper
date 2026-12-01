<script lang="ts">
  import { cn } from '$lib/utils.js'
  import type { DiffLine } from '../shared/types'

  let { path, lines }: { path: string; lines: DiffLine[] } = $props()
  const SIGN = { add: '+', del: '−', ctx: ' ' } as const
</script>

<figure class="overflow-hidden rounded-md border border-border font-mono text-small" data-testid="diff">
  <figcaption class="border-b border-border bg-surface px-3 py-1 text-text-2">{path}</figcaption>
  <pre class="overflow-x-auto py-1">{#each lines as l, i (i)}<div
        class={cn(
          'px-3 whitespace-pre',
          l.kind === 'add' && 'bg-success-bg text-success-fg',
          l.kind === 'del' && 'bg-danger-bg text-danger-fg',
        )}><span aria-hidden="true" class="mr-2 select-none opacity-60">{SIGN[l.kind]}</span>{#if l.kind !== 'ctx'}<span
            class="sr-only">{l.kind === 'add' ? 'добавлено: ' : 'удалено: '}</span>{/if}{l.text || ' '}</div>{/each}</pre>
</figure>
