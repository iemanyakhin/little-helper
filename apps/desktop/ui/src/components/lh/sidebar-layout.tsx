import type { ComponentProps, ReactNode } from 'react'
import { Extended } from '@/app/mode'
import { cn } from '@/lib/utils'

// The window frame of docs/design/prototypes (app.css .window): a 40 px title bar with the
// search field in the middle, the sidebar, the content and the status bar, which is an
// Extended-mode addition (ui-research §5: Extended adds, never moves).

export function SidebarLayout({
  sidebar,
  header,
  statusBar,
  sidebarHidden = false,
  banner,
  children,
  className,
}: {
  sidebar: ReactNode
  header?: ReactNode
  statusBar?: ReactNode
  /** A window-wide notice above the content (it does not scroll with it). */
  banner?: ReactNode
  sidebarHidden?: boolean
  children: ReactNode
  className?: string
}) {
  return (
    <div className={cn('lh-window', className)}>
      {header ?? <div />}
      <div className="lh-main" data-sidebar={sidebarHidden ? 'hidden' : 'shown'}>
        {sidebar}
        {banner ? (
          <div className="lh-banner-stack">
            {banner}
            <main className="lh-content" id="content" tabIndex={-1}>
              {children}
            </main>
          </div>
        ) : (
          <main className="lh-content" id="content" tabIndex={-1}>
            {children}
          </main>
        )}
      </div>
      {statusBar ? <Extended>{statusBar}</Extended> : <div />}
    </div>
  )
}

export function Sidebar({ className, label, ...props }: ComponentProps<'nav'> & { label: string }) {
  return <nav aria-label={label} className={cn('lh-sidebar', className)} {...props} />
}

export function SidebarSection({ title, children }: { title?: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-px">
      {title && <div className="nav-group">{title}</div>}
      {children}
    </div>
  )
}

export function SidebarItem({
  className,
  current = false,
  icon,
  count,
  children,
  ...props
}: ComponentProps<'a'> & { current?: boolean; icon?: ReactNode; count?: ReactNode }) {
  return (
    <a aria-current={current ? 'page' : undefined} className={cn('nav-item', className)} {...props}>
      {icon}
      <span className="label">{children}</span>
      {count}
    </a>
  )
}

export function SidebarSeparator() {
  return <div className="nav-sep" role="separator" />
}

export function SidebarSpacer() {
  return <div className="flex-1" />
}

export function StatusBar({ className, ...props }: ComponentProps<'footer'>) {
  return <footer className={cn('lh-statusbar', className)} {...props} />
}
