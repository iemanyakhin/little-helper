import { useState } from 'react'
import {
  CommandDialog,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandShortcut,
} from '@/components/ui/command'
import { fuzzyScore } from '@/lib/fuzzy'
import { sr } from '@/lib/search'
import type { Command } from '@/lib/types'
import { t } from '@/strings'
import { COMMANDS, GROUPS, PRODUCTIVITY_COMMANDS } from './commands'
import { useMode } from './mode'

interface Props {
  open: boolean
  onOpenChange: (open: boolean) => void
  onRun: (cmd: Command) => void
  /** The productivity module is on (its screens are offered). */
  productivity?: boolean
}

/** ⌘K: fuzzy search that also matches a query typed in the wrong keyboard layout. */
export function CommandPalette({ open, onOpenChange, onRun, productivity = true }: Props) {
  const [mode] = useMode()
  const [query, setQuery] = useState('')
  const q = query.trim()
  // a closed palette starts empty next time (however it was closed)
  const [wasOpen, setWasOpen] = useState(open)
  if (open !== wasOpen) {
    setWasOpen(open)
    if (!open) setQuery('')
  }
  return (
    <CommandDialog
      open={open}
      onOpenChange={onOpenChange}
      title={t.paletteTitle}
      description={t.paletteDescription}
      commandProps={{ filter: fuzzyScore, loop: true, label: t.paletteTitle }}
    >
      <CommandInput placeholder={t.palettePlaceholder} value={query} onValueChange={setQuery} />
      <CommandList>
        <CommandEmpty>{t.paletteEmpty}</CommandEmpty>
        {GROUPS.map((g) => (
          <CommandGroup key={g} heading={g}>
            {COMMANDS.filter((c) => c.group === g && (productivity || !PRODUCTIVITY_COMMANDS.includes(c.id))).map((c) => (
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
                {c.id === 'view.mode' && (
                  <CommandShortcut>{mode === 'extended' ? t.modeExtended : t.modeSimple}</CommandShortcut>
                )}
                {c.shortcut && <CommandShortcut>{c.shortcut}</CommandShortcut>}
              </CommandItem>
            ))}
          </CommandGroup>
        ))}
        {q.length >= 2 && (
          // search mode: the typed words go to the document search (spec: desktop-search)
          <CommandGroup heading={sr.nav} forceMount>
            <CommandItem
              forceMount
              value={`search-docs ${q}`}
              onSelect={() => {
                onOpenChange(false)
                onRun({ id: 'search.docs', title: sr.paletteItem(q), group: sr.nav, keywords: [q] })
              }}
            >
              {sr.paletteItem(q)}
              <CommandShortcut>↵</CommandShortcut>
            </CommandItem>
          </CommandGroup>
        )}
      </CommandList>
    </CommandDialog>
  )
}
