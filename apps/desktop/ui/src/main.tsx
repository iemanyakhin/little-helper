import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { App } from './app/App'
import { createModeStore } from './app/mode'
import { createThemeStore } from './app/theme'
import './index.css'

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App themeStore={createThemeStore()} modeStore={createModeStore()} />
  </StrictMode>,
)
