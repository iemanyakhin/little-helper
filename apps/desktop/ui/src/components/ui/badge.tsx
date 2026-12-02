import { cva, type VariantProps } from 'class-variance-authority'
import type { ComponentProps } from 'react'
import { cn } from '@/lib/utils'

// Status is never colour alone: every badge carries its text (WCAG 1.4.1).
export const badgeVariants = cva(
  'inline-flex h-5 shrink-0 items-center gap-1 rounded-xs px-1.5 text-caption font-medium whitespace-nowrap tabular',
  {
    variants: {
      variant: {
        neutral: 'bg-hover text-fg-2',
        success: 'bg-success-bg text-success-fg',
        warning: 'bg-warning-bg text-warning-fg',
        danger: 'bg-danger-bg text-danger-fg',
        info: 'bg-info-bg text-info-fg',
        outline: 'border border-line bg-transparent text-fg-2',
      },
    },
    defaultVariants: { variant: 'neutral' },
  },
)

export function Badge({ className, variant, ...props }: ComponentProps<'span'> & VariantProps<typeof badgeVariants>) {
  return <span data-slot="badge" className={cn(badgeVariants({ variant }), className)} {...props} />
}
