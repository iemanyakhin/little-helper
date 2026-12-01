import { ChevronDown } from 'lucide-react'
import type { ComponentProps } from 'react'
import { cn } from '@/lib/utils'
import { fieldClass } from './input'

// A styled native <select>: forms with long option lists (models) and the keyboard behaviour
// of the platform; the Radix Select stays for menus that need custom items.
export function NativeSelect({ className, children, ...props }: ComponentProps<'select'>) {
  return (
    <span className={cn('relative inline-flex min-w-0', className)}>
      <select
        data-slot="native-select"
        className={cn(fieldClass, 'h-(--lh-size-control) cursor-default appearance-none truncate pr-7')}
        {...props}
      >
        {children}
      </select>
      <ChevronDown
        className="pointer-events-none absolute top-1/2 right-2 size-3.5 -translate-y-1/2 text-fg-2"
        aria-hidden
      />
    </span>
  )
}
