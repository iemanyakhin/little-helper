import { defineConfig, devices } from '@playwright/test'

// README screenshots (showcase/showcase.spec.ts), WebKit, 1440×900. Run: `npm run showcase`.
export default defineConfig({
  testDir: 'showcase',
  reporter: 'list',
  timeout: 60_000,
  workers: 2,
  use: { ...devices['Desktop Safari'], baseURL: 'http://localhost:5306', viewport: { width: 1440, height: 900 } },
  webServer: {
    command: 'npm run build && npx vite preview --port 5306 --strictPort',
    port: 5306,
    reuseExistingServer: !process.env.CI,
    timeout: 120_000,
  },
})
