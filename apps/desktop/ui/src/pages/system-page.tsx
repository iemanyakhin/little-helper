import type { ReactNode } from 'react'
import { href, type ExtendedPage } from '@/app/route'
import { ex } from '@/lib/extensions'
import { t } from '@/strings'

/** «Система» tabs in order (nav-v2): each tab is one of the Extended routes. */
export const SYSTEM_TABS: [ExtendedPage, string][] = [
  ['activity', t.navActivity],
  ['models', t.navModels],
  ['permissions', t.navPermissions],
  ['extensions', ex.nav],
  ['mcp', t.navMcp],
  ['memdebug', t.navMemDebug],
]

/**
 * «Система» (change nav-v2): one sidebar item of Extended mode for the six service screens,
 * shown as tabs above the screen. The old routes (`#/activity`, …) stay and open their tab.
 */
export function SystemTabs({ tab, children }: { tab: ExtendedPage; children: ReactNode }) {
  return (
    <div className="flex min-h-full flex-col">
      <nav aria-label={t.navSystem}>
        <ul className="lh-linktabs" data-testid="system-tabs">
          {SYSTEM_TABS.map(([page, label]) => (
            <li key={page}>
              <a href={href({ page })} aria-current={page === tab ? 'page' : undefined}>
                {label}
              </a>
            </li>
          ))}
        </ul>
      </nav>
      <div className="min-h-0 flex-1">{children}</div>
    </div>
  )
}
