// API compatibility with the running service (add-api-compat-check; spec desktop-app
// "Outdated service"). The Rust side compares `/v1/health` features with what this build
// needs (`DaemonStatus.missing`) and maps the daemon's unknown-route 404 to `service_outdated`.

import type { Page } from '@/app/route'

/** The command that replaces the running service with the current build. */
export const UPDATE_COMMAND = 'lh service update'

/** Error code of a call the running service does not know. */
export const OUTDATED_CODE = 'service_outdated'

/** Feature group (lh_proto::compat) each screen needs; screens absent here need only the core API. */
export const PAGE_FEATURE: Partial<Record<Page, string>> = {
  today: 'briefs',
  inbox: 'inbox',
  actions: 'tasks',
  goals: 'goals',
  goal: 'goals',
  review: 'reviews',
  projects: 'workspaces',
  project: 'workspaces',
  extensions: 'skills',
  people: 'people',
  person: 'people',
}

/** A command failed because the service is older than the app. */
export function isOutdated(e: unknown): boolean {
  if (!e || typeof e !== 'object') return false
  const c = e as { code?: unknown; message?: unknown }
  return c.code === OUTDATED_CODE || (c.code === 'not_found' && c.message === 'unknown route')
}

/** The feature `page` needs, when the service lacks it. */
export function missingFor(page: Page, missing: readonly string[]): string | null {
  const f = PAGE_FEATURE[page]
  return f && missing.includes(f) ? f : null
}
