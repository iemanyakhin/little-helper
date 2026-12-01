import {
  CommandDialog,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandShortcut,
} from '@/components/ui/command'
import { COMMANDS, GROUPS } from '@/shared/commands'
import { fuzzyScore } from '@/shared/fuzzy'
import { t } from '@/shared/strings'
import type { Command } from '@/shared/types'

interface Props {
  open: boolean
  onOpenChange: (open: boolean) => void
  onRun: (cmd: Command) => void
}

export function CommandPalette({ open, onOpenChange, onRun }: Props) {
  return (
    <CommandDialog
      open={open}
      onOpenChange={onOpenChange}
      title={t.paletteTitle}
      description={t.paletteDescription}
      showCloseButton={false}
      className="top-[20%] translate-y-0 rounded-lg shadow-[var(--lh-shadow-2)] sm:max-w-[560px]"
      commandProps={{ filter: fuzzyScore, loop: true }}
    >
      <CommandInput placeholder={t.palettePlaceholder} />
      <CommandList className="max-h-[360px]">
        <CommandEmpty>{t.paletteEmpty}</CommandEmpty>
        {GROUPS.map((g) => (
          <CommandGroup key={g} heading={g}>
            {COMMANDS.filter((c) => c.group === g).map((c) => (
              <CommandItem
                key={c.id}
                value={c.title}
                keywords={c.keywords}
                onSelect={() => {
                  onOpenChange(false)
                  onRun(c)
                }}
              >
                {c.title}
                {c.shortcut && <CommandShortcut>{c.shortcut}</CommandShortcut>}
              </CommandItem>
            ))}
          </CommandGroup>
        ))}
      </CommandList>
    </CommandDialog>
  )
}
