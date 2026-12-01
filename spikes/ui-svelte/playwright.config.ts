import { defineConfig, devices } from '@playwright/test'

export default defineConfig({
  testDir: 'e2e',
  use: { baseURL: 'http://localhost:5302' },
  projects: [{ name: 'webkit', use: { ...devices['Desktop Safari'] } }],
  webServer: { command: 'npm run build && npx vite preview --port 5302 --strictPort', port: 5302, reuseExistingServer: true },
})
