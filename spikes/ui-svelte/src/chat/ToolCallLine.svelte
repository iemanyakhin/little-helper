<script lang="ts">
  import ChevronRight from '@lucide/svelte/icons/chevron-right'
  import LoaderCircle from '@lucide/svelte/icons/loader-circle'
  import * as Collapsible from '$lib/components/ui/collapsible/index.js'
  import { t } from '../shared/strings'
  import type { ToolCall } from '../shared/types'

  let { tool }: { tool: ToolCall } = $props()
  let running = $derived(tool.status === 'running')
</script>

<Collapsible.Root class="group/tool text-small text-text-2" data-testid="tool-line">
  <Collapsible.Trigger
    class="flex items-center gap-1.5 rounded-sm px-1 -mx-1 h-6 hover:bg-hover focus-visible:outline-2 focus-visible:outline-ring"
    aria-label={`${tool.label}. ${t.toolShow}`}
  >
    {#if running}
      <LoaderCircle class="size-3.5 animate-spin" aria-hidden="true" />
    {:else}
      <ChevronRight class="size-3.5 transition-transform group-data-[state=open]/tool:rotate-90" aria-hidden="true" />
    {/if}
    <span>{tool.label}</span>
    <span class="text-text-3">· {running ? t.toolRunning : tool.summary}</span>
  </Collapsible.Trigger>
  <Collapsible.Content>
    <pre class="mt-1 ml-5 rounded-sm bg-surface px-2 py-1.5 font-mono text-small whitespace-pre-wrap">{tool.name} {tool.detail}{#if tool.ms}<span class="text-text-3 tabular"> · {tool.ms} мс</span>{/if}</pre>
  </Collapsible.Content>
</Collapsible.Root>
