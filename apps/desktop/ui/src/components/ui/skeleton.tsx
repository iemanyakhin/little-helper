import type { ComponentProps } from 'react'
import { cn } from '@/lib/utils'

/** Placeholder while loading; hidden from assistive tech (announce loading on the container). */
export function Skeleton({ className, ...props }: ComponentProps<'div'>) {
  return <div data-slot="skeleton" aria-hidden className={cn('animate-pulse rounded-sm bg-active', className)} {...props} />
}
