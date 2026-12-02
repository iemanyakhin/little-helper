import { defineConfig, devices } from '@playwright/test'

// One WebKit smoke test (the engine family of WKWebView in Tauri on macOS)
// against the production build served with the app's CSP.
export default defineConfig({
  testDir: 'e2e',
  reporter: 'list',
  use: { baseURL: 'http://localhost:5302', reducedMotion: 'reduce' },
  projects: [{ name: 'webkit', use: { ...devices['Desktop Safari'], viewport: { width: 1100, height: 800 } } }],
  webServer: {
    command: 'npm run build && npx vite preview --port 5302 --strictPort',
    port: 5302,
    reuseExistingServer: !process.env.CI,
    timeout: 120_000,
  },
})
