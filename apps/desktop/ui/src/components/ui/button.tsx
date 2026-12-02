import { cva, type VariantProps } from 'class-variance-authority'
import { Slot } from 'radix-ui'
import type { ComponentProps } from 'react'
import { cn } from '@/lib/utils'

// Mirrors .btn in docs/design/prototypes/app.css: 28 px control height, 24 px small.
export const buttonVariants = cva(
  'inline-flex shrink-0 cursor-default items-center justify-center gap-1.5 rounded-sm border font-medium whitespace-nowrap select-none transition-colors duration-(--lh-duration-fast) disabled:pointer-events-none disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:size-4 [&_svg]:shrink-0',
  {
    variants: {
      variant: {
        primary: 'border-transparent bg-accent text-on-accent hover:bg-accent-hover',
        secondary: 'border-control bg-surface text-fg hover:bg-hover',
        ghost: 'border-transparent bg-transparent text-fg-2 hover:bg-hover hover:text-fg',
        danger: 'border-control bg-surface text-danger-fg hover:bg-danger-bg',
        link: 'h-auto border-transparent px-0 text-accent-text underline-offset-4 hover:underline',
      },
      size: {
        default: 'h-(--lh-size-control) px-3 text-body',
        sm: 'h-(--lh-size-control-sm) px-2 text-small',
        icon: 'size-(--lh-size-control) p-0',
      },
    },
    defaultVariants: { variant: 'secondary', size: 'default' },
  },
)

export interface ButtonProps extends ComponentProps<'button'>, VariantProps<typeof buttonVariants> {
  /** Render the child element (e.g. a link) with button styles. */
  asChild?: boolean
}

export function Button({ className, variant, size, asChild = false, type, ...props }: ButtonProps) {
  const Comp = asChild ? Slot.Root : 'button'
  return (
    <Comp
      data-slot="button"
      type={asChild ? undefined : (type ?? 'button')}
      className={cn(buttonVariants({ variant, size }), className)}
      {...props}
    />
  )
}
