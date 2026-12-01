import { useMemo, useSyncExternalStore } from 'react'

// Hash routes of the main window:
//   '' | '#/chat'              new chat
//   '#/chat/<id>[/<seq>]'      a thread (scrolled to event <seq>, from a fact's source link)
//   '#/memory[/<factId>]'      Memory (the fact highlighted)
//   '#/settings', '#/components'
export type Page = 'chat' | 'memory' | 'settings' | 'components'

export interface Route {
  page: Page
  threadId?: string
  seq?: number
  factId?: string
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
      return parts[1] ? { page: 'memory', factId: parts[1] } : { page: 'memory' }
    case 'settings':
      return { page: 'settings' }
    case 'components':
      return { page: 'components' }
    case 'chat': {
      if (!parts[1]) return { page: 'chat' }
      const seq = Number(parts[2])
      return Number.isInteger(seq) && seq > 0
        ? { page: 'chat', threadId: parts[1], seq }
        : { page: 'chat', threadId: parts[1] }
    }
    default:
      return { page: 'chat' }
  }
}

export function href(r: Route): string {
  const e = encodeURIComponent
  switch (r.page) {
    case 'chat':
      return r.threadId ? `#/chat/${e(r.threadId)}${r.seq ? `/${r.seq}` : ''}` : '#/chat'
    case 'memory':
      return r.factId ? `#/memory/${e(r.factId)}` : '#/memory'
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
