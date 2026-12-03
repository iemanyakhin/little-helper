import { Check, ChevronRight } from 'lucide-react'
import { DropdownMenu as M } from 'radix-ui'
import type { ComponentProps } from 'react'
import { cn } from '@/lib/utils'

// Menus such as a thread's «…» (Radix DropdownMenu: arrow keys, typeahead, Esc, focus return).

/** Non-modal: the rest of the window stays in the accessibility tree (no aria-hidden over
 *  focusable content, axe `aria-hidden-focus`); Esc and outside clicks still close it. */
export function DropdownMenu({ modal = false, ...props }: ComponentProps<typeof M.Root>) {
  return <M.Root modal={modal} {...props} />
}
export const DropdownMenuTrigger = M.Trigger
export const DropdownMenuSub = M.Sub
export const DropdownMenuRadioGroup = M.RadioGroup

const content =
  'z-(--lh-z-popover) min-w-48 rounded-md border border-line bg-raised p-1 text-body text-fg shadow-1 outline-none data-[state=open]:animate-in data-[state=open]:fade-in-0'

const item =
  'relative flex h-8 cursor-default select-none items-center gap-2 rounded-sm px-2 outline-none data-[highlighted]:bg-hover data-[disabled]:opacity-50'

export function DropdownMenuContent({ className, sideOffset = 4, align = 'end', ...props }: ComponentProps<typeof M.Content>) {
  return (
    <M.Portal>
      <M.Content data-slot="dropdown-menu-content" sideOffset={sideOffset} align={align} className={cn(content, className)} {...props} />
    </M.Portal>
  )
}

export function DropdownMenuItem({ className, variant, ...props }: ComponentProps<typeof M.Item> & { variant?: 'danger' }) {
  return <M.Item className={cn(item, variant === 'danger' && 'text-danger-fg', className)} {...props} />
}

export function DropdownMenuLabel({ className, ...props }: ComponentProps<typeof M.Label>) {
  return <M.Label className={cn('px-2 py-1 text-small text-fg-2', className)} {...props} />
}

export function DropdownMenuSeparator({ className, ...props }: ComponentProps<typeof M.Separator>) {
  return <M.Separator className={cn('my-1 h-px bg-line', className)} {...props} />
}

export function DropdownMenuSubTrigger({ className, children, ...props }: ComponentProps<typeof M.SubTrigger>) {
  return (
    <M.SubTrigger className={cn(item, 'data-[state=open]:bg-hover', className)} {...props}>
      {children}
      <ChevronRight aria-hidden className="ml-auto size-3.5" strokeWidth={1.5} />
    </M.SubTrigger>
  )
}

export function DropdownMenuSubContent({ className, ...props }: ComponentProps<typeof M.SubContent>) {
  return (
    <M.Portal>
      <M.SubContent className={cn(content, 'max-h-80 overflow-auto', className)} {...props} />
    </M.Portal>
  )
}

export function DropdownMenuRadioItem({ className, children, ...props }: ComponentProps<typeof M.RadioItem>) {
  return (
    <M.RadioItem className={cn(item, 'pl-7', className)} {...props}>
      <span className="absolute left-2 flex size-3.5 items-center justify-center">
        <M.ItemIndicator>
          <Check aria-hidden className="size-3.5" strokeWidth={2} />
        </M.ItemIndicator>
      </span>
      {children}
    </M.RadioItem>
  )
}
