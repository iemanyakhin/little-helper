import { useSyncExternalStore } from 'react'

// Hash routes of the new UI: '' = home, '#/components' = the component gallery.
export type Route = 'home' | 'components'

export function parseRoute(hash: string): Route {
  return hash.replace(/^#\/?/, '') === 'components' ? 'components' : 'home'
}

const subscribe = (cb: () => void) => {
  window.addEventListener('hashchange', cb)
  return () => window.removeEventListener('hashchange', cb)
}

export function useRoute(): Route {
  return parseRoute(useSyncExternalStore(subscribe, () => window.location.hash))
}

export function navigate(route: Route) {
  window.location.hash = route === 'home' ? '' : `#/${route}`
}
