import { readFileSync } from 'node:fs'
import path from 'node:path'
import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// The app's CSP (src-tauri/tauri.conf.json). `vite preview` serves the build with it,
// so the Playwright smoke test sees the same violations the Tauri webview would.
const tauriConf = JSON.parse(readFileSync(path.resolve(import.meta.dirname, '../src-tauri/tauri.conf.json'), 'utf8'))
const csp: string = tauriConf.app.security.csp

export default defineConfig({
  // Relative asset URLs: the same build works from tauri://localhost/ and from a subpath.
  base: './',
  plugins: [react(), tailwindcss()],
  resolve: { alias: { '@': path.resolve(import.meta.dirname, './src') } },
  build: {
    target: 'safari16',
    outDir: 'dist',
    emptyOutDir: true,
    // The main window and the quick ask window (src-tauri: WebviewUrl "quick.html").
    rollupOptions: {
      input: {
        main: path.resolve(import.meta.dirname, 'index.html'),
        quick: path.resolve(import.meta.dirname, 'quick.html'),
        // Mermaid in a hidden frame of the chat (add-chat-diagrams)
        diagram: path.resolve(import.meta.dirname, 'diagram.html'),
      },
    },
  },
  preview: { headers: { 'Content-Security-Policy': csp } },
})
