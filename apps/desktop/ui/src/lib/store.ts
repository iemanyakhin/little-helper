// A tiny persisted value with subscribe/get/set, used by the theme and the mode
// (spec: design-system, Theming / Simple and Extended modes). The storage is an
// adapter so the mode can later live in daemon settings (`PATCH /v1/settings`).

export interface Storage {
  read(key: string): string | null
  write(key: string, value: string | null): void
}

export const localStorageAdapter: Storage = {
  read(key) {
    try {
      return window.localStorage.getItem(key)
    } catch {
      return null
    }
  },
  write(key, value) {
    try {
      if (value === null) window.localStorage.removeItem(key)
      else window.localStorage.setItem(key, value)
    } catch {
      // storage unavailable (private mode): keep the value in memory only
    }
  },
}

export interface Store<T extends string> {
  get(): T
  set(value: T): void
  subscribe(listener: () => void): () => void
}

/** A persisted string enum; unknown stored values fall back to `fallback`. */
export function persisted<T extends string>(
  key: string,
  allowed: readonly T[],
  fallback: T,
  storage: Storage = localStorageAdapter,
): Store<T> {
  const parse = (v: string | null): T => (allowed.includes(v as T) ? (v as T) : fallback)
  let value = parse(storage.read(key))
  const listeners = new Set<() => void>()
  return {
    get: () => value,
    set(next) {
      if (next === value) return
      value = next
      storage.write(key, next === fallback ? null : next)
      listeners.forEach((l) => l())
    },
    subscribe(listener) {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
  }
}
