// Installs the fake app bridge (src/testing/fake-tauri.ts) before the page's own scripts:
// Playwright injects init scripts through the browser protocol, so the app's CSP still
// applies to everything the page itself loads.
import type { Page } from '@playwright/test'
import { installFakeTauri, type FakeOptions } from '../src/testing/fake-tauri.ts'

export const withFake = (page: Page, opts: FakeOptions = {}) => page.addInitScript(installFakeTauri, opts)
