import { defineConfig, devices } from '@playwright/test'

// Prototype ↔ app comparison (compare/compare.spec.ts), WebKit, 1440×900 at DPR 1.
export default defineConfig({
  testDir: 'compare',
  reporter: 'list',
  timeout: 180_000,
  workers: 2,
  use: { ...devices['Desktop Safari'], baseURL: 'http://localhost:5302', viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 },
  webServer: {
    command: 'npm run build && npx vite preview --port 5302 --strictPort',
    port: 5302,
    reuseExistingServer: !process.env.CI,
    timeout: 120_000,
  },
})
