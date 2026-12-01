import '@testing-library/jest-dom/vitest'
import { cleanup } from '@testing-library/react'
import { afterEach } from 'vitest'

// Node-environment tests (scripts/*.test.mjs) share this file; DOM setup only under jsdom.
if (typeof window !== 'undefined') {
  // Without `globals: true` Testing Library does not unmount between tests.
  afterEach(() => {
    cleanup()
    window.localStorage.clear()
    delete document.documentElement.dataset.theme
    window.location.hash = ''
    // the fake app bridge (src/testing/fake-tauri.ts)
    delete (window as { __TAURI__?: unknown }).__TAURI__
    delete (window as { __LH_FAKE__?: unknown }).__LH_FAKE__
  })

  // jsdom lacks these; cmdk and Radix use them.
  globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
  }
  Element.prototype.scrollIntoView ??= function () {}
  Element.prototype.hasPointerCapture ??= () => false
  Element.prototype.releasePointerCapture ??= () => {}
  window.matchMedia ??= (query: string) =>
    ({
      matches: false,
      media: query,
      onchange: null,
      addListener() {},
      removeListener() {},
      addEventListener() {},
      removeEventListener() {},
      dispatchEvent: () => false,
    }) as MediaQueryList
}
