import { Blocks, Brain, Home, MessageSquare, Search } from 'lucide-react'
import { lazy, Suspense, useEffect, useState } from 'react'
import { Sidebar, SidebarItem, SidebarLayout, SidebarSection, SidebarSpacer, StatusBar } from '@/components/lh/sidebar-layout'
import { Button } from '@/components/ui/button'
import { Kbd } from '@/components/ui/kbd'
import { Switch } from '@/components/ui/switch'
import { toast, Toaster } from '@/components/ui/toast'
import { TooltipProvider } from '@/components/ui/tooltip'
import { openUrl } from '@/lib/nav'
import type { Store } from '@/lib/store'
import { LEGACY, listen } from '@/lib/tauri'
import type { Command } from '@/lib/types'
import { HomePage } from '@/pages/home-page'
import { t } from '@/strings'
import { ModeProvider, useMode, type Mode } from './mode'
import { CommandPalette } from './palette'
import { navigate, useRoute } from './route'
import { ThemeProvider, useTheme, type Theme } from './theme'

// The gallery is a dev page: loaded only when opened.
const ComponentsPage = lazy(() => import('@/pages/components-page').then((m) => ({ default: m.ComponentsPage })))

export function App({ themeStore, modeStore }: { themeStore: Store<Theme>; modeStore: Store<Mode> }) {
  return (
    <ThemeProvider store={themeStore}>
      <ModeProvider store={modeStore}>
        <TooltipProvider>
          <Shell />
          <Toaster />
        </TooltipProvider>
      </ModeProvider>
    </ThemeProvider>
  )
}

function Shell() {
  const route = useRoute()
  const [mode, setMode] = useMode()
  const [, setTheme] = useTheme()
  const [paletteOpen, setPaletteOpen] = useState(false)

  // ⌘K anywhere toggles the palette.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key.toLowerCase() === 'k' && (e.metaKey || e.ctrlKey) && !e.altKey && !e.shiftKey) {
        e.preventDefault()
        setPaletteOpen((o) => !o)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  // The quick ask window asks the main window to open a thread or the model choice;
  // until A6 those live in the legacy chat (spec: Desktop app serves the new UI).
  useEffect(() => {
    const offThread = listen('open-thread', (id) => openUrl(LEGACY.thread(String(id))))
    const offModel = listen('choose-model', () => openUrl(LEGACY.chooseModel))
    return () => {
      offThread()
      offModel()
    }
  }, [])

  const run = (c: Command) => {
    switch (c.id) {
      case 'go.home':
        return navigate('home')
      case 'go.components':
        return navigate('components')
      case 'go.chat':
        return openUrl(LEGACY.chat)
      case 'go.memory':
        return openUrl(LEGACY.memory)
      case 'new.chat':
        return openUrl(LEGACY.newChat)
      case 'view.mode':
        return setMode(mode === 'extended' ? 'simple' : 'extended')
      case 'view.theme.system':
        return setTheme('system')
      case 'view.theme.light':
        return setTheme('light')
      case 'view.theme.dark':
        return setTheme('dark')
      default:
        toast({ title: t.notYet(c.title) })
    }
  }

  const header = (
    <header className="grid h-10 grid-cols-[1fr_minmax(0,420px)_1fr] items-center gap-4 border-b border-line bg-sidebar px-4">
      <span className="font-semibold">{t.appTitle}</span>
      <Button
        variant="secondary"
        size="sm"
        className="w-full justify-start bg-app text-fg-2"
        onClick={() => setPaletteOpen(true)}
        aria-keyshortcuts="Meta+K"
      >
        <Search aria-hidden />
        <span className="flex-1 text-left">{t.searchHint}</span>
        <Kbd>⌘K</Kbd>
      </Button>
      <label className="flex items-center justify-end gap-2 text-small text-fg-2">
        {t.modeLabel}
        <Switch checked={mode === 'extended'} onCheckedChange={(on) => setMode(on ? 'extended' : 'simple')} />
      </label>
    </header>
  )

  const sidebar = (
    <Sidebar label={t.appTitle}>
      <SidebarItem href="#/" current={route === 'home'} icon={<Home aria-hidden />}>
        {t.navHome}
      </SidebarItem>
      <SidebarSection title={t.navLegacy}>
        <SidebarItem href={LEGACY.chat} icon={<MessageSquare aria-hidden />}>
          {t.navChat}
        </SidebarItem>
        <SidebarItem href={LEGACY.memory} icon={<Brain aria-hidden />}>
          {t.navMemory}
        </SidebarItem>
      </SidebarSection>
      <SidebarSpacer />
      <SidebarSection title={t.navDev}>
        <SidebarItem href="#/components" current={route === 'components'} icon={<Blocks aria-hidden />}>
          {t.navComponents}
        </SidebarItem>
      </SidebarSection>
    </Sidebar>
  )

  return (
    <>
      <SidebarLayout
        header={header}
        sidebar={sidebar}
        statusBar={
          <StatusBar data-testid="status-bar">
            <span>{t.homeTitle}</span>
            <span>{route === 'components' ? t.navComponents : t.navHome}</span>
          </StatusBar>
        }
      >
        {route === 'components' ? (
          <Suspense fallback={null}>
            <ComponentsPage />
          </Suspense>
        ) : (
          <HomePage />
        )}
      </SidebarLayout>
      <CommandPalette open={paletteOpen} onOpenChange={setPaletteOpen} onRun={run} />
    </>
  )
}
