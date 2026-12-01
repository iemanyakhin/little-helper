<script lang="ts">
  import * as Command from '$lib/components/ui/command/index.js'
  import { COMMANDS, GROUPS } from '../shared/commands'
  import { fuzzyScore } from '../shared/fuzzy'
  import { t } from '../shared/strings'
  import type { Command as Cmd } from '../shared/types'

  let { open = $bindable(false), onRun }: { open?: boolean; onRun: (cmd: Cmd) => void } = $props()
</script>

<Command.Dialog
  bind:open
  title={t.paletteTitle}
  description={t.paletteDescription}
  showCloseButton={false}
  class="top-[20%] translate-y-0 rounded-lg shadow-[var(--lh-shadow-2)] sm:max-w-[560px]"
  filter={fuzzyScore}
  loop
>
  <Command.Input placeholder={t.palettePlaceholder} />
  <Command.List class="max-h-[360px]">
    <Command.Empty>{t.paletteEmpty}</Command.Empty>
    {#each GROUPS as g (g)}
      <Command.Group heading={g}>
        {#each COMMANDS.filter((c) => c.group === g) as c (c.id)}
          <Command.Item
            value={c.title}
            keywords={c.keywords}
            onSelect={() => {
              open = false
              onRun(c)
            }}
          >
            {c.title}
            {#if c.shortcut}<Command.Shortcut>{c.shortcut}</Command.Shortcut>{/if}
          </Command.Item>
        {/each}
      </Command.Group>
    {/each}
  </Command.List>
</Command.Dialog>
