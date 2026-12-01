import { defineConfig, devices } from '@playwright/test'

export default defineConfig({
  testDir: 'e2e',
  use: { baseURL: 'http://localhost:5301' },
  projects: [{ name: 'webkit', use: { ...devices['Desktop Safari'] } }],
  webServer: { command: 'npm run build && npx vite preview --port 5301 --strictPort', port: 5301, reuseExistingServer: true },
})
