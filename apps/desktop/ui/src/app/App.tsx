import {
  Activity,
  Blocks,
  Brain,
  Cpu,
  History,
  Inbox,
  ListChecks,
  MessageSquare,
  Plug,
  Plus,
  ScanSearch,
  Search,
  Settings,
  ShieldCheck,
  Sun,
} from 'lucide-react'
import { lazy, Suspense, useCallback, useEffect, useMemo, useState, type ReactNode } from 'react'
import { Sidebar, SidebarItem, SidebarLayout, SidebarSection, SidebarSpacer, StatusBar } from '@/components/lh/sidebar-layout'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Kbd } from '@/components/ui/kbd'
import { Switch } from '@/components/ui/switch'
import { toast, Toaster } from '@/components/ui/toast'
import { TooltipProvider } from '@/components/ui/tooltip'
import { invoke, type ModelList, type SettingsView, type Thread } from '@/lib/api'
import { commandError, shortTime } from '@/lib/chat/format'
import { openUrl } from '@/lib/nav'
import type { Store } from '@/lib/store'
import { LEGACY, listen } from '@/lib/tauri'
import type { Command } from '@/lib/types'
import { ActionsPage } from '@/pages/actions-page'
import { ActivityPage } from '@/pages/activity-page'
import { ChatPage } from '@/pages/chat-page'
import { InboxPage } from '@/pages/inbox-page'
import { McpLogPage } from '@/pages/mcp-log-page'
import { MemoryDebugPage } from '@/pages/memory-debug-page'
import { ModelsPage } from '@/pages/models-page'
import { PermissionsPage } from '@/pages/permissions-page'
import { TodayPage } from '@/pages/today-page'
import { MemoryPage } from '@/pages/memory-page'
import { ModelChoiceDialog } from '@/pages/model-choice'
import { ServiceScreen } from '@/pages/service-screen'
import { SettingsPage } from '@/pages/settings-page'
import { t } from '@/strings'
import { DataContext, isNotRunning, type AppData, type Banner } from './data'
import { ModeProvider, useMode, useModeSync, type Mode } from './mode'
import { CommandPalette } from './palette'
import { navigate, useRoute, type Page, type Route } from './route'
import { ThemeProvider, useTheme, type Theme } from './theme'

// The gallery is a dev page: loaded only when opened.
const ComponentsPage = lazy(() => import('@/pages/components-page').then((m) => ({ default: m.ComponentsPage })))

/** Pending candidates poll (add-memory-ui design §2). */
const BADGE_POLL_MS = 30_000

export function App({ themeStore, modeStore }: { themeStore: Store<Theme>; modeStore: Store<Mode> }) {
  return (
    <ThemeProvider store={themeStore}>
      <ModeProvider store={modeStore}>
        <TooltipProvider>
          <Main />
          <Toaster />
        </TooltipProvider>
      </ModeProvider>
    </ThemeProvider>
  )
}

type Status = { kind: 'loading' } | { kind: 'service'; error: string | null } | { kind: 'ready'; version: string | null }

/** Startup (desktop-app "Startup and service"): health, then the service screen or the shell. */
function Main() {
  const [status, setStatus] = useState<Status>({ kind: 'loading' })
  const boot = useCallback(async () => {
    try {
      const h = await invoke('health')
      setStatus(h.running ? { kind: 'ready', version: h.version ?? null } : { kind: 'service', error: h.error ?? null })
    } catch (e) {
      setStatus({ kind: 'service', error: commandError(e) })
    }
  }, [])
  useEffect(() => {
    let live = true
    invoke('health').then(
      (h) => live && setStatus(h.running ? { kind: 'ready', version: h.version ?? null } : { kind: 'service', error: h.error ?? null }),
      (e) => live && setStatus({ kind: 'service', error: commandError(e) }),
    )
    return () => {
      live = false
    }
  }, [])

  if (status.kind === 'loading')
    return (
      <p className="m-0 p-8 text-fg-2" role="status">
        {t.loading}
      </p>
    )
  if (status.kind === 'service')
    return (
      <ServiceScreen
        error={status.error}
        onRetry={boot}
        onStarted={(h) => setStatus({ kind: 'ready', version: h.version ?? null })}
      />
    )
  return <Shell version={status.version} onDown={(error) => setStatus({ kind: 'service', error })} />
}

function Shell({ version, onDown }: { version: string | null; onDown: (error: string | null) => void }) {
  const route = useRoute()
  const [mode, setMode] = useMode()
  const [, setTheme] = useTheme()
  const [paletteOpen, setPaletteOpen] = useState(false)
  const [threads, setThreads] = useState<Thread[] | null>(null)
  const [pending, setPending] = useState(0)
  const [models, setModels] = useState<ModelList | null>(null)
  const [settings, setSettings] = useState<SettingsView>({ default_model: null })
  const [banner, setBanner] = useState<Banner | null>(null)
  const [choosing, setChoosing] = useState(false)
  // ui.mode in the daemon settings wins over the local copy; every change is written back
  useModeSync(settings, setSettings)
  // The chat stays mounted (it keeps following its thread) while other pages are shown.
  const [lastChat, setLastChat] = useState<Route>(route.page === 'chat' ? route : { page: 'chat' })
  if (route.page === 'chat' && route !== lastChat) setLastChat(route)
  const chatRoute = route.page === 'chat' ? route : lastChat

  const fail = useCallback(
    (e: unknown) => {
      if (isNotRunning(e)) onDown((e as { message?: string }).message ?? null)
      else setBanner({ text: commandError(e), warn: false })
    },
    [onDown],
  )
  const refreshThreads = useCallback(async () => {
    try {
      setThreads(await invoke('list_threads'))
    } catch (e) {
      fail(e)
    }
  }, [fail])
  const refreshPending = useCallback(async () => {
    try {
      setPending((await invoke('memory_candidates')).length)
    } catch {
      // the daemon is down: the chat shows that
    }
  }, [])
  const reloadModels = useCallback(async () => {
    try {
      const [m, s] = await Promise.all([invoke('list_models'), invoke('get_settings')])
      setModels(m)
      setSettings(s)
      return [m, s] as const
    } catch (e) {
      fail(e)
      return null
    }
  }, [fail])

  // Main window: models and threads, then the first-run model choice (desktop-app
  // "First-run default model"); the review badge is polled.
  useEffect(() => {
    let live = true
    void (async () => {
      const [r] = await Promise.all([reloadModels(), refreshThreads()])
      void refreshPending()
      if (live && r && !r[1].default_model) setChoosing(true)
    })()
    const timer = setInterval(() => void refreshPending(), BADGE_POLL_MS)
    return () => {
      live = false
      clearInterval(timer)
    }
  }, [reloadModels, refreshThreads, refreshPending])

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

  // From the quick ask window: open a thread, or the default model choice.
  useEffect(() => {
    const offThread = listen('open-thread', (id) => navigate({ page: 'chat', threadId: String(id) }))
    const offModel = listen('choose-model', () => setChoosing(true))
    return () => {
      offThread()
      offModel()
    }
  }, [])

  const reloadModelsQuietly = useCallback(async () => void (await reloadModels()), [reloadModels])

  const data: AppData = useMemo(
    () => ({
      threads,
      refreshThreads,
      pending,
      setPending,
      refreshPending,
      models,
      settings,
      setSettings,
      reloadModels: reloadModelsQuietly,
      banner,
      setBanner,
      fail,
      openModelChoice: () => setChoosing(true),
    }),
    [threads, refreshThreads, pending, refreshPending, models, settings, reloadModelsQuietly, banner, fail],
  )

  const run = (c: Command) => {
    switch (c.id) {
      case 'go.chat':
        return navigate(chatRoute)
      case 'new.chat':
        return navigate({ page: 'chat' })
      case 'go.memory':
        return navigate({ page: 'memory' })
      case 'go.settings':
        return navigate({ page: 'settings' })
      case 'go.components':
        return navigate({ page: 'components' })
      case 'go.today':
        return navigate({ page: 'today' })
      case 'go.inbox':
        return navigate({ page: 'inbox' })
      case 'go.actions':
        return navigate({ page: 'actions' })
      case 'go.activity':
        return navigate({ page: 'activity' })
      case 'go.models':
        return navigate({ page: 'models' })
      case 'go.permissions':
        return navigate({ page: 'permissions' })
      case 'go.mcp':
        return navigate({ page: 'mcp' })
      case 'go.memdebug':
        return navigate({ page: 'memdebug' })
      case 'go.legacy':
        return openUrl(LEGACY.chat)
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
      <Button variant="primary" className="mb-2 w-full justify-start" onClick={() => navigate({ page: 'chat' })}>
        <Plus aria-hidden />
        {t.newThread}
      </Button>
      <SidebarItem href="#/today" current={route.page === 'today'} icon={<Sun aria-hidden />}>
        {t.navToday}
      </SidebarItem>
      <SidebarItem href="#/inbox" current={route.page === 'inbox'} icon={<Inbox aria-hidden />}>
        {t.navInbox}
      </SidebarItem>
      <SidebarItem href="#/actions" current={route.page === 'actions'} icon={<ListChecks aria-hidden />}>
        {t.navActions}
      </SidebarItem>
      <SidebarItem
        href="#/chat"
        current={route.page === 'chat' && !route.threadId}
        icon={<MessageSquare aria-hidden />}
        onClick={(e) => {
          e.preventDefault()
          navigate(chatRoute)
        }}
      >
        {t.navChat}
      </SidebarItem>
      <SidebarItem
        href="#/memory"
        current={route.page === 'memory'}
        icon={<Brain aria-hidden />}
        badge={pending ? <Badge variant="info" aria-label={`${t.memoryProposed}: ${pending}`}>{pending}</Badge> : undefined}
      >
        {t.navMemory}
      </SidebarItem>
      <SidebarItem href="#/settings" current={route.page === 'settings'} icon={<Settings aria-hidden />}>
        {t.navSettings}
      </SidebarItem>
      {mode === 'extended' && (
        <SidebarSection title={t.navExtended}>
          {EXTENDED_NAV.map(([page, label, icon]) => (
            <SidebarItem key={page} href={`#/${page}`} current={route.page === page} icon={icon}>
              {label}
            </SidebarItem>
          ))}
        </SidebarSection>
      )}
      <SidebarSection title={t.navThreads}>
        <ThreadList threads={threads} current={chatRoute.threadId} active={route.page === 'chat'} />
      </SidebarSection>
      <SidebarSpacer />
      <SidebarItem href={LEGACY.chat} icon={<History aria-hidden />}>
        {t.navOldUi}
      </SidebarItem>
      <SidebarSection title={t.navDev}>
        <SidebarItem href="#/components" current={route.page === 'components'} icon={<Blocks aria-hidden />}>
          {t.navComponents}
        </SidebarItem>
      </SidebarSection>
    </Sidebar>
  )

  return (
    <DataContext value={data}>
      <SidebarLayout
        header={header}
        sidebar={sidebar}
        statusBar={
          <StatusBar data-testid="status-bar">
            <span>
              {t.statusDaemon} {version ?? ''}
            </span>
            <span>{settings.default_model ?? t.defaultModel}</span>
          </StatusBar>
        }
      >
        <ChatPage active={route.page === 'chat'} threadId={chatRoute.threadId} focusSeq={chatRoute.seq} />
        {route.page === 'memory' && <MemoryPage highlight={route.factId ?? null} />}
        {route.page === 'settings' && <SettingsPage />}
        {route.page === 'today' && <TodayPage />}
        {route.page === 'inbox' && <InboxPage />}
        {route.page === 'actions' && <ActionsPage />}
        {route.page === 'activity' && <ActivityPage />}
        {route.page === 'models' && <ModelsPage />}
        {route.page === 'permissions' && <PermissionsPage />}
        {route.page === 'mcp' && <McpLogPage />}
        {route.page === 'memdebug' && <MemoryDebugPage />}
        {route.page === 'components' && (
          <Suspense fallback={null}>
            <ComponentsPage />
          </Suspense>
        )}
      </SidebarLayout>
      <CommandPalette open={paletteOpen} onOpenChange={setPaletteOpen} onRun={run} />
      <ModelChoiceDialog open={choosing} onOpenChange={setChoosing} />
    </DataContext>
  )
}

/** Extended-only screens (ui-research §5); ⌘K opens them in both modes. */
const EXTENDED_NAV: [Page, string, ReactNode][] = [
  ['activity', t.navActivity, <Activity aria-hidden key="i" />],
  ['models', t.navModels, <Cpu aria-hidden key="i" />],
  ['permissions', t.navPermissions, <ShieldCheck aria-hidden key="i" />],
  ['mcp', t.navMcp, <Plug aria-hidden key="i" />],
  ['memdebug', t.navMemDebug, <ScanSearch aria-hidden key="i" />],
]

function ThreadList({ threads, current, active }: { threads: Thread[] | null; current?: string; active: boolean }) {
  if (!threads) return null
  if (!threads.length) return <p className="m-0 px-2 py-1 text-small text-fg-2">{t.noThreads}</p>
  return (
    <ul className="m-0 flex list-none flex-col gap-px p-0" aria-label={t.navThreads}>
      {threads.map((th) => (
        <li key={th.id}>
          <SidebarItem
            href={`#/chat/${encodeURIComponent(th.id)}`}
            current={active && th.id === current}
            className="h-auto flex-col items-start gap-0 py-1"
          >
            <span className="w-full truncate">{th.title || t.untitled}</span>
            <span className="text-caption text-fg-2 tabular">{shortTime(th.updated_at)}</span>
          </SidebarItem>
        </li>
      ))}
    </ul>
  )
}
