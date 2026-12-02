import type { ComponentProps } from 'react'
import { cn } from '@/lib/utils'

export const fieldClass =
  'w-full min-w-0 rounded-sm border border-control bg-surface px-2.5 text-body text-fg placeholder:text-fg-3 transition-colors duration-(--lh-duration-fast) focus-visible:border-ring disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-danger-solid'

export function Input({ className, type = 'text', ...props }: ComponentProps<'input'>) {
  return <input data-slot="input" type={type} className={cn(fieldClass, 'h-(--lh-size-control)', className)} {...props} />
}
