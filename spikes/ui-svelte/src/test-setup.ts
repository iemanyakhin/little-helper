import '@testing-library/jest-dom/vitest'

// jsdom lacks these; bits-ui uses them.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
}
Element.prototype.scrollIntoView ??= function () {}
