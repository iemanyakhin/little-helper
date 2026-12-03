import { useMemo, useSyncExternalStore } from 'react'

// Hash routes of the main window:
//   '' | '#/chat'              new chat
//   '#/chat/new/<projectId>'   new chat in a workspace project (add-chat-organization)
//   '#/chat/archive'           the chat list shows the archive
//   '#/chat/<id>[/<seq>]'      a thread (scrolled to event <seq>, from a fact's source link)
//   '#/memory[/<factId>]'      Memory (the fact highlighted); '#/memory/proposed' its third tab
//   '#/system'                 «Система» (Extended; its tabs are the Extended routes below, nav-v2)
//   '#/settings', '#/components'
//   '#/welcome'                                               (first-run wizard, add-onboarding-wizard)
//   '#/today', '#/inbox', '#/actions'                         (add-ui-modes, both modes)
//   '#/goals', '#/goals/<id>'                                  (add-goals: list, goal page)
//   '#/projects', '#/projects/<id>'                           (add-projects: list, project page)
//   '#/people', '#/people/<id>'                               (add-people-v0: list, person page)
//   '#/search[/<query>]'                                      (add-search-ui: document search)
//   '#/review'                                                 (weekly review)
//   '#/activity', '#/models', '#/permissions', '#/mcp', '#/extensions', '#/memdebug' (Extended)
export const SIMPLE_PAGES = ['today', 'inbox', 'actions'] as const
export const EXTENDED_PAGES = ['activity', 'models', 'permissions', 'mcp', 'extensions', 'memdebug'] as const
export type ExtendedPage = (typeof EXTENDED_PAGES)[number]
export type Page =
  | 'chat'
  | 'memory'
  | 'settings'
  | 'components'
  | 'goals'
  | 'goal'
  | 'projects'
  | 'project'
  | 'review'
  | 'search'
  | 'people'
  | 'person'
  | 'welcome'
  | 'system'
  | (typeof SIMPLE_PAGES)[number]
  | ExtendedPage

const PLAIN: readonly string[] = ['settings', 'components', 'review', 'welcome', 'system', ...SIMPLE_PAGES, ...EXTENDED_PAGES]

export interface Route {
  page: Page
  threadId?: string
  seq?: number
  factId?: string
  goalId?: string
  workspaceId?: string
  /** Person (entity) id (`person`). */
  personId?: string
  /** Search query (`search`). */
  query?: string
  /** Memory shows «Предложено запомнить» (`#/memory/proposed`). */
  proposed?: boolean
  /** Settings section (`#/settings/<section>`). */
  section?: string
  /** New chat in this workspace project (`chat`). */
  newIn?: string
  /** The chat list shows the archive (`chat`). */
  archive?: boolean
}

export function parseRoute(hash: string): Route {
  const parts = hash
    .replace(/^#\/?/, '')
    .split('/')
    .filter(Boolean)
    .map((p) => {
      try {
        return decodeURIComponent(p)
      } catch {
        return p
      }
    })
  switch (parts[0]) {
    case 'memory':
      if (parts[1] === 'proposed') return { page: 'memory', proposed: true }
      return parts[1] ? { page: 'memory', factId: parts[1] } : { page: 'memory' }
    case 'goals':
      return parts[1] ? { page: 'goal', goalId: parts[1] } : { page: 'goals' }
    case 'projects':
      return parts[1] ? { page: 'project', workspaceId: parts[1] } : { page: 'projects' }
    case 'people':
      return parts[1] ? { page: 'person', personId: parts[1] } : { page: 'people' }
    case 'search':
      return parts[1] ? { page: 'search', query: parts.slice(1).join('/') } : { page: 'search' }
    case 'settings':
      return parts[1] ? { page: 'settings', section: parts[1] } : { page: 'settings' }
    case 'chat': {
      if (!parts[1]) return { page: 'chat' }
      if (parts[1] === 'new') return parts[2] ? { page: 'chat', newIn: parts[2] } : { page: 'chat' }
      if (parts[1] === 'archive' && !parts[2]) return { page: 'chat', archive: true }
      const seq = Number(parts[2])
      return Number.isInteger(seq) && seq > 0
        ? { page: 'chat', threadId: parts[1], seq }
        : { page: 'chat', threadId: parts[1] }
    }
    default:
      return PLAIN.includes(parts[0]) ? { page: parts[0] as Page } : { page: 'chat' }
  }
}

export function href(r: Route): string {
  const e = encodeURIComponent
  switch (r.page) {
    case 'chat':
      if (r.threadId) return `#/chat/${e(r.threadId)}${r.seq ? `/${r.seq}` : ''}`
      if (r.newIn) return `#/chat/new/${e(r.newIn)}`
      return r.archive ? '#/chat/archive' : '#/chat'
    case 'memory':
      return r.factId ? `#/memory/${e(r.factId)}` : r.proposed ? '#/memory/proposed' : '#/memory'
    case 'goals':
      return '#/goals'
    case 'goal':
      return r.goalId ? `#/goals/${e(r.goalId)}` : '#/goals'
    case 'projects':
      return '#/projects'
    case 'project':
      return r.workspaceId ? `#/projects/${e(r.workspaceId)}` : '#/projects'
    case 'people':
      return '#/people'
    case 'person':
      return r.personId ? `#/people/${e(r.personId)}` : '#/people'
    case 'search':
      return r.query ? `#/search/${e(r.query)}` : '#/search'
    case 'settings':
      return r.section ? `#/settings/${e(r.section)}` : '#/settings'
    default:
      return `#/${r.page}`
  }
}

const subscribe = (cb: () => void) => {
  window.addEventListener('hashchange', cb)
  return () => window.removeEventListener('hashchange', cb)
}

export function useRoute(): Route {
  const hash = useSyncExternalStore(subscribe, () => window.location.hash)
  return useMemo(() => parseRoute(hash), [hash])
}

export function navigate(r: Route) {
  window.location.hash = href(r)
}
