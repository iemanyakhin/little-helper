import { useState, useSyncExternalStore } from 'react'

// A mutable value outside React state with explicit change notification: the thread view
// changes on every streamed delta, so it is mutated in place (as the legacy screens did) and
// re-rendered at most once per animation frame instead of being copied per item.

export class Box<T> {
  private value: T
  private version = 0
  private frame = 0
  private listeners = new Set<() => void>()

  constructor(value: T) {
    this.value = value
  }

  get = () => this.value
  snapshot = () => this.version
  subscribe = (l: () => void) => {
    this.listeners.add(l)
    return () => {
      this.listeners.delete(l)
    }
  }

  /** Replace the value and re-render now. */
  set(value: T) {
    this.value = value
    this.changed()
  }

  /** The value was mutated: re-render now. */
  changed() {
    if (this.frame) cancelAnimationFrame(this.frame)
    this.frame = 0
    this.version++
    this.listeners.forEach((l) => l())
  }

  /** The value was mutated: re-render on the next frame (many stream items per frame). */
  changedSoon() {
    if (this.frame) return
    this.frame = requestAnimationFrame(() => {
      this.frame = 0
      this.changed()
    })
  }
}

/** A box owned by the component, and its current value (re-rendered on change). */
export function useBox<T>(init: () => T): [T, Box<T>, number] {
  const [box] = useState(() => new Box(init()))
  const version = useSyncExternalStore(box.subscribe, box.snapshot)
  return [box.get(), box, version]
}
