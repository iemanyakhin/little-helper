import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { createModeStore, ModeProvider } from '@/app/mode'
import { createThemeStore, ThemeProvider } from '@/app/theme'
import { QuickAsk } from './quick-ask'
import '../index.css'

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <ThemeProvider store={createThemeStore()}>
      <ModeProvider store={createModeStore()}>
        <QuickAsk />
      </ModeProvider>
    </ThemeProvider>
  </StrictMode>,
)
