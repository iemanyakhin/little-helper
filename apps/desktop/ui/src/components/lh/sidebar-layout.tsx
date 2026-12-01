import { Slot } from 'radix-ui'
import type { ComponentProps, ReactNode } from 'react'
import { Extended } from '@/app/mode'
import { cn } from '@/lib/utils'

// Window frame from docs/design/prototypes: sidebar + content; the status bar is an
// Extended-mode addition (ui-research §5: Extended adds, never moves).

export function SidebarLayout({
  sidebar,
  header,
  statusBar,
  children,
  className,
}: {
  sidebar: ReactNode
  header?: ReactNode
  statusBar?: ReactNode
  children: ReactNode
  className?: string
}) {
  return (
    <div className={cn('grid h-full grid-rows-[auto_minmax(0,1fr)_auto] bg-app', className)}>
      {header ?? <div />}
      <div className="grid min-h-0 grid-cols-[var(--lh-size-sidebar)_minmax(0,1fr)]">
        {sidebar}
        <main className="relative min-w-0 overflow-auto">{children}</main>
      </div>
      {statusBar ? <Extended>{statusBar}</Extended> : <div />}
    </div>
  )
}

export function Sidebar({ className, label, ...props }: ComponentProps<'nav'> & { label: string }) {
  return (
    <nav
      aria-label={label}
      className={cn('relative flex flex-col gap-px overflow-auto border-r border-line bg-sidebar p-2', className)}
      {...props}
    />
  )
}

export function SidebarSection({ title, children }: { title?: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-px">
      {title && <div className="px-2 pt-3 pb-1 text-caption text-fg-2">{title}</div>}
      {children}
    </div>
  )
}

export function SidebarItem({
  className,
  current = false,
  icon,
  badge,
  asChild = false,
  children,
  ...props
}: ComponentProps<'a'> & { current?: boolean; icon?: ReactNode; badge?: ReactNode; asChild?: boolean }) {
  const Comp = asChild ? Slot.Root : 'a'
  return (
    <Comp
      aria-current={current ? 'page' : undefined}
      className={cn(
        'flex h-(--lh-size-control) items-center gap-2 rounded-sm px-2 text-body text-fg-2 no-underline select-none hover:bg-hover hover:text-fg aria-[current=page]:bg-active aria-[current=page]:font-medium aria-[current=page]:text-fg [&_svg]:size-4 [&_svg]:shrink-0',
        className,
      )}
      {...props}
    >
      {icon}
      <Slot.Slottable>{children}</Slot.Slottable>
      {badge && <span className="ml-auto">{badge}</span>}
    </Comp>
  )
}

export function SidebarSpacer() {
  return <div className="flex-1" />
}

export function StatusBar({ className, ...props }: ComponentProps<'footer'>) {
  return (
    <footer
      className={cn(
        'flex h-6.5 items-center gap-5 overflow-hidden border-t border-line bg-sidebar px-4 text-small whitespace-nowrap text-fg-2 tabular',
        className,
      )}
      {...props}
    />
  )
}
