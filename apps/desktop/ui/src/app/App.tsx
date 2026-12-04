import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { Icon, type IconName } from '@/components/lh/icons'
import { usd } from '@/components/lh/page'
import {
  Sidebar,
  SidebarItem,
  SidebarLayout,
  SidebarSeparator,
  SidebarSpacer,
  StatusBar,
} from '@/components/lh/sidebar-layout'
import { toast, Toaster } from '@/components/ui/toast'
import { VoiceInput } from '@/components/lh/voice-input'
import { captureText } from '@/lib/capture'
import { TooltipProvider } from '@/components/ui/tooltip'
import { inApp, invoke, type ModelList, type SettingsView, type Thread } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { openUrl } from '@/lib/nav'
import type { Store } from '@/lib/store'
import { LEGACY, listen } from '@/lib/tauri'
import type { Command } from '@/lib/types'
import { g, goalsOn } from '@/lib/goals'
import { ActionsPage } from '@/pages/actions-page'
import { GoalPage } from '@/pages/goal-page'
import { GoalsPage } from '@/pages/goals-page'
import { ProjectPage } from '@/pages/project-page'
import { ProjectsPage } from '@/pages/projects-page'
import { SearchPage } from '@/pages/search-page'
import { pj } from '@/lib/workspaces'
import { useDaemonEvents } from '@/pages/reminders'
import { ReviewPage } from '@/pages/review-page'
import { rv } from '@/lib/review'
import { ActivityPage } from '@/pages/activity-page'
import { ChatPage } from '@/pages/chat-page'
import { InboxPage } from '@/pages/inbox-page'
import { McpLogPage } from '@/pages/mcp-log-page'
import { MemoryDebugPage } from '@/pages/memory-debug-page'
import { ModelsPage } from '@/pages/models-page'
import { PermissionsPage } from '@/pages/permissions-page'
import { ExtensionsPage } from '@/pages/extensions-page'
import { PeoplePage } from '@/pages/people-page'
import { PersonPage } from '@/pages/person-page'
import { TodayPage } from '@/pages/today-page'
import { MemoryPage } from '@/pages/memory-page'
import { ModelChoiceDialog } from '@/pages/model-choice'
import { ServiceScreen } from '@/pages/service-screen'
import { OutdatedBanner, OutdatedNotice } from '@/components/lh/outdated'
import { isOutdated, missingFor } from '@/lib/compat'
import type { DaemonStatus } from '@/lib/api'
import { SettingsPage } from '@/pages/settings-page'
import { SystemTabs } from '@/pages/system-page'
import { Wizard } from '@/pages/wizard'
import { needsOnboarding } from '@/lib/onboarding'
import { ob } from '@/strings-onboarding'
import { t } from '@/strings'
import { DataContext, isNotRunning, type AppData, type Banner } from './data'
import { ModeProvider, useMode, useModeSync, type Mode } from './mode'
import { CommandPalette } from './palette'
import { THREADS_CHANGED_EVENT } from '@/lib/chat/threads'
import { EXTENDED_PAGES, navigate, useRoute, type ExtendedPage, type Page, type Route } from './route'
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
          {/* ⌥Space where no field takes dictation: a thought for the Inbox (simplify-voice-ux) */}
          <VoiceInput global primary={false} onText={(said) => void captureText(said)} />
          <Toaster />
        </TooltipProvider>
      </ModeProvider>
    </ThemeProvider>
  )
}

type Status =
  | { kind: 'loading' }
  | { kind: 'service'; error: string | null }
  | { kind: 'ready'; version: string | null; missing: string[]; outdated: boolean }

/** A health answer as the screen to show (an outdated service still runs the shell). */
const statusOf = (h: DaemonStatus): Status =>
  h.running
    ? { kind: 'ready', version: h.version ?? null, missing: h.missing ?? [], outdated: Boolean(h.outdated) }
    : { kind: 'service', error: h.error ?? null }

/** A first request from the wizard's last step: a new chat with it, opened. */
async function startChat(text: string) {
  try {
    const r = await invoke('send_message', { threadId: null, text, model: null })
    navigate({ page: 'chat', threadId: r.thread.id })
  } catch {
    navigate({ page: 'chat' })
  }
}

/** Health re-check while the shell runs: a service updated meanwhile drops the banner. */
const HEALTH_POLL_MS = 30_000

/**
 * Startup (desktop-app "Startup and service"): health, then the service screen or the shell.
 * The health answer also says whether the service is older than the app ("Outdated service"),
 * checked again on reconnect, on a timer and after a call the service did not know.
 */
function Main() {
  const [status, setStatus] = useState<Status>({ kind: 'loading' })
  const route = useRoute()
  // first run (add-onboarding-wizard): the wizard opens by itself until «Готово»/«Пропустить»;
  // later only from Settings or ⌘K (`#/welcome`)
  const [firstRun, setFirstRun] = useState(false)
  const [health, setHealth] = useState<DaemonStatus | null>(null)
  const boot = useCallback(async () => {
    try {
      setStatus(statusOf(await invoke('health')))
    } catch (e) {
      setStatus({ kind: 'service', error: commandError(e) })
    }
  }, [])
  // while the shell runs: only the compatibility part changes (a lost daemon shows up in calls)
  const recheck = useCallback(async () => {
    try {
      const h = await invoke('health')
      if (!h.running) return
      setStatus((s) =>
        s.kind === 'ready' &&
        (s.outdated !== Boolean(h.outdated) || (h.missing ?? []).join() !== s.missing.join() || s.version !== (h.version ?? null))
          ? statusOf(h)
          : s,
      )
    } catch {
      // the next call reports it
    }
  }, [])
  useEffect(() => {
    let live = true
    void (async () => {
      try {
        const h = await invoke('health')
        if (!live) return
        setHealth(h)
        const settings = h.running ? await invoke('get_settings').catch(() => null) : null
        if (!live) return
        setFirstRun(needsOnboarding(h, settings))
        setStatus(statusOf(h))
      } catch (e) {
        if (live) setStatus({ kind: 'service', error: commandError(e) })
      }
    })()
    return () => {
      live = false
    }
  }, [])
  const ready = status.kind === 'ready'
  useEffect(() => {
    if (!ready) return
    const timer = setInterval(() => void recheck(), HEALTH_POLL_MS)
    return () => clearInterval(timer)
  }, [ready, recheck])

  if (status.kind === 'loading')
    return (
      <p className="m-0 p-8 text-fg-2" role="status">
        {t.loading}
      </p>
    )
  if (firstRun || route.page === 'welcome')
    return (
      <Wizard
        status={health}
        onStatus={(h) => {
          setHealth(h)
          setStatus(statusOf(h))
        }}
        onDone={(q) => {
          setFirstRun(false)
          if (q) void startChat(q)
          else navigate({ page: 'chat' })
          void recheck()
        }}
      />
    )
  if (status.kind === 'service')
    return <ServiceScreen error={status.error} onRetry={boot} onStarted={(h) => setStatus(statusOf(h))} />
  return (
    <Shell
      version={status.version}
      missing={status.missing}
      outdated={status.outdated}
      onOutdated={recheck}
      onUpdated={(h) => {
        setHealth(h)
        setStatus(statusOf(h))
      }}
      onDown={(error) => setStatus({ kind: 'service', error })}
    />
  )
}

/** Is the "Productivity and goals" module on (its screens are in the sidebar only then). */
export const productivityOn = (s: SettingsView) =>
  Boolean((s.values?.modules as { productivity?: { enabled?: boolean } } | undefined)?.productivity?.enabled)

/** Providers that run on this machine (lh-models presets: `ollama` is the local one). */
const LOCAL_PROVIDERS = ['ollama']
const isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent)

/** Status bar figures (Extended): today's spend and the memory size, when the daemon reports them. */
interface Figures {
  todayUsd: number | null
  facts: number | null
}

function Shell({
  version,
  missing,
  outdated,
  onOutdated,
  onUpdated,
  onDown,
}: {
  version: string | null
  missing: string[]
  outdated: boolean
  onOutdated: () => void
  onUpdated: (h: DaemonStatus) => void
  onDown: (error: string | null) => void
}) {
  const route = useRoute()
  const [mode, setMode] = useMode()
  const [, setTheme] = useTheme()
  const [paletteOpen, setPaletteOpen] = useState(false)
  const [sidebarHidden, setSidebarHidden] = useState(false)
  const [threads, setThreads] = useState<Thread[] | null>(null)
  const [pending, setPending] = useState(0)
  const [inbox, setInbox] = useState<number | null>(null)
  const [figures, setFigures] = useState<Figures>({ todayUsd: null, facts: null })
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
  const productivity = productivityOn(settings)
  const goals = goalsOn(settings)
  // delivered reminders and a ready weekly review: toasts (the system notification is Rust's)
  useDaemonEvents()

  const fail = useCallback(
    (e: unknown) => {
      if (isNotRunning(e)) onDown((e as { message?: string }).message ?? null)
      else if (isOutdated(e)) {
        // the update hint; the window banner says it already once health knows
        onOutdated()
        if (!outdated) setBanner({ text: t.serviceOutdated, warn: true })
      } else setBanner({ text: commandError(e), warn: false })
    },
    [onDown, onOutdated, outdated],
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
  const refreshInbox = useCallback(async () => {
    try {
      setInbox((await invoke('inbox_list', { status: 'inbox' })).length)
    } catch {
      setInbox(null)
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
  // "First-run default model"); the badges are polled.
  useEffect(() => {
    let live = true
    void (async () => {
      const [r] = await Promise.all([reloadModels(), refreshThreads()])
      void refreshPending()
      if (live && r && !r[1].default_model) setChoosing(true)
    })()
    const timer = setInterval(() => {
      void refreshPending()
      void refreshThreads()
    }, BADGE_POLL_MS)
    return () => {
      live = false
      clearInterval(timer)
    }
  }, [reloadModels, refreshThreads, refreshPending])

  // The Inbox counter exists only with the productivity module.
  useEffect(() => {
    if (!productivity) return
    void Promise.resolve().then(refreshInbox)
    const timer = setInterval(() => void refreshInbox(), BADGE_POLL_MS)
    return () => clearInterval(timer)
  }, [productivity, refreshInbox])

  // Status bar figures, in Extended mode only (nothing is shown that the daemon did not report).
  useEffect(() => {
    if (mode !== 'extended') return
    let live = true
    const load = async () => {
      const [u, f] = await Promise.allSettled([invoke('usage', { days: 1 }), invoke('memory_list')])
      if (!live) return
      setFigures({
        todayUsd: u.status === 'fulfilled' ? u.value.total.cost_usd : null,
        facts: f.status === 'fulfilled' ? f.value.filter((x) => !x.valid_to).length : null,
      })
    }
    void load()
    const timer = setInterval(() => void load(), BADGE_POLL_MS)
    return () => {
      live = false
      clearInterval(timer)
    }
  }, [mode])

  const chatRouteRef = useRef(chatRoute)
  const routeRef = useRef(route)
  const threadsRef = useRef(threads)
  const modeRef = useRef(mode)
  useEffect(() => {
    chatRouteRef.current = chatRoute
    routeRef.current = route
    threadsRef.current = threads
    modeRef.current = mode
  })

  // the daemon announced a change of the thread list (add-chat-organization)
  useEffect(() => listen(THREADS_CHANGED_EVENT, () => void refreshThreads()), [refreshThreads])

  // ⌘K palette, ⌘\ sidebar, ⌘N new chat, ⌘, settings, ⌘1…⌘6 screens (prototype app.js).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey
      if (!mod || e.altKey || e.shiftKey) return
      const k = e.key.toLowerCase()
      if (k === 'k' || k === 'л') {
        e.preventDefault()
        setPaletteOpen((o) => !o)
      } else if (e.key === '\\') {
        e.preventDefault()
        setSidebarHidden((h) => !h)
      } else if (k === 'n' || k === 'т') {
        e.preventDefault()
        navigate(newChatFrom(routeRef.current, threadsRef.current))
      } else if (e.key === ',') {
        e.preventDefault()
        navigate({ page: 'settings' })
      } else if (/^[1-7]$/.test(e.key)) {
        const page = SCREEN_KEYS[e.key]
        if (page && (page !== 'system' || modeRef.current === 'extended')) {
          e.preventDefault()
          navigate(page === 'chat' ? chatRouteRef.current : { page })
        }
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
      inbox: productivity ? inbox : null,
      refreshInbox,
      models,
      settings,
      setSettings,
      reloadModels: reloadModelsQuietly,
      banner,
      setBanner,
      fail,
      openModelChoice: () => setChoosing(true),
    }),
    [threads, refreshThreads, pending, refreshPending, inbox, productivity, refreshInbox, models, settings, reloadModelsQuietly, banner, fail],
  )

  const run = (c: Command) => {
    switch (c.id) {
      case 'go.chat':
        return navigate(chatRoute)
      case 'new.chat':
        return navigate(newChatFrom(route, threads))
      case 'go.system':
        return navigate({ page: 'activity' })
      case 'chats.archive':
        return navigate({ page: 'chat', archive: true })
      case 'go.projects':
        return navigate({ page: 'projects' })
      case 'go.search':
        return navigate({ page: 'search' })
      case 'search.docs':
        return navigate({ page: 'search', query: c.keywords[0] })
      case 'go.memory':
        return navigate({ page: 'memory' })
      case 'go.people':
        return navigate({ page: 'people' })
      case 'go.settings':
        return navigate({ page: 'settings' })
      case 'setup.wizard':
        return navigate({ page: 'welcome' })
      case 'setup.update':
      case 'setup.keys':
        return navigate({ page: 'settings', section: c.id === 'setup.update' ? 'service' : 'keys' })
      case 'go.components':
        return navigate({ page: 'components' })
      case 'go.today':
        return navigate({ page: 'today' })
      case 'go.inbox':
        return navigate({ page: 'inbox' })
      case 'go.actions':
        return navigate({ page: 'actions' })
      case 'go.review':
        return navigate({ page: 'review' })
      case 'go.activity':
        return navigate({ page: 'activity' })
      case 'go.models':
        return navigate({ page: 'models' })
      case 'go.permissions':
        return navigate({ page: 'permissions' })
      case 'go.mcp':
        return navigate({ page: 'mcp' })
      case 'go.extensions':
        return navigate({ page: 'extensions' })
      case 'go.memdebug':
        return navigate({ page: 'memdebug' })
      case 'go.legacy':
        return openUrl(LEGACY.chat)
      case 'view.mode':
        return setMode(mode === 'extended' ? 'simple' : 'extended')
      case 'view.sidebar':
        return setSidebarHidden((h) => !h)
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

  // Threads waiting for an approval: the title bar pill and the chat counter.
  const waiting = (threads ?? []).filter((th) => th.status === 'waiting_approval')
  const provider = settings.default_model?.split('/')[0]
  const local = provider ? LOCAL_PROVIDERS.includes(provider) : null

  const header = (
    <header className="lh-titlebar" data-tauri-drag-region>
      <div className="left" data-tauri-drag-region>
        {/* room for the macOS traffic lights of the overlay title bar */}
        {isMac && inApp() && <span className="w-14 shrink-0" data-tauri-drag-region aria-hidden />}
        <button
          type="button"
          className="inline-grid size-(--lh-size-control) place-items-center rounded-sm text-fg-2 hover:bg-hover hover:text-fg"
          onClick={() => setSidebarHidden((h) => !h)}
          aria-label={sidebarHidden ? t.showSidebar : t.hideSidebar}
          aria-pressed={!sidebarHidden}
          aria-keyshortcuts="Meta+Backslash"
        >
          <Icon name="sidebar" />
        </button>
      </div>
      <button type="button" className="lh-searchbtn" onClick={() => setPaletteOpen(true)} aria-keyshortcuts="Meta+K">
        <Icon name="search" size={14} />
        <span>{t.searchHint}</span>
        <span className="lh-kbd">⌘K</span>
      </button>
      <div className="right" data-tauri-drag-region>
        {waiting.length > 0 && (
          <button
            type="button"
            className="inline-flex h-5 items-center rounded-xs bg-warning-bg px-1.5 text-caption font-medium whitespace-nowrap text-warning-fg tabular"
            title={t.needDecisionHint}
            onClick={() => navigate({ page: 'chat', threadId: waiting[0].id })}
          >
            {t.needDecision(waiting.length)}
          </button>
        )}
        {local !== null && (
          <span className="privacy" data-tauri-drag-region>
            <span className={local ? 'dot local' : 'dot cloud'} aria-hidden />
            {local ? t.localOnly : t.cloudAllowed}
          </span>
        )}
      </div>
    </header>
  )

  const item = (page: Page, label: string, icon: IconName, count?: ReactNode) => (
    <SidebarItem
      key={page}
      href={`#/${page}`}
      current={isCurrent(page, route.page)}
      icon={<Icon name={icon} />}
      count={
        count ??
        (missingFor(page, missing) ? <span className="upd" role="img" aria-label={ob.needsUpdateDot} title={ob.needsUpdateDot} /> : undefined)
      }
      onClick={
        page === 'chat'
          ? (e) => {
              e.preventDefault()
              navigate(chatRoute)
            }
          : undefined
      }
    >
      {label}
    </SidebarItem>
  )

  // Navigation v2 (change nav-v2): six items in Simple mode, one «Система» item in Extended;
  // Actions, the weekly review, people and search are reached from their screens and ⌘K.
  const sidebar = (
    <Sidebar label={t.appTitle}>
      {productivity && item('today', t.navToday, 'today')}
      {productivity &&
        item(
          'inbox',
          t.navInbox,
          'inbox',
          inbox ? (
            <span className="count" aria-label={`${t.navInbox}: ${inbox}`}>
              {inbox}
            </span>
          ) : undefined,
        )}
      {item(
        'chat',
        t.navChat,
        'chat',
        waiting.length ? (
          <span className="count attn" title={t.needDecisionHint} aria-label={`${t.needDecisionHint}: ${waiting.length}`}>
            {waiting.length}
          </span>
        ) : undefined,
      )}
      {item('projects', pj.nav, 'folder')}
      {goals && item('goals', g.title, 'goals')}
      {item(
        'memory',
        t.navMemory,
        'memory',
        pending ? (
          <span className="count" aria-label={`${t.memoryProposed}: ${pending}`}>
            {pending}
          </span>
        ) : undefined,
      )}
      {mode === 'extended' && (
        <>
          <SidebarSeparator />
          {item('system', t.navSystem, 'activity')}
        </>
      )}
      <SidebarSpacer />
      {item('settings', t.navSettings, 'settings')}
    </Sidebar>
  )

  const running = (threads ?? []).filter((th) => th.status !== 'idle').length
  // a screen whose feature the running service lacks shows the update hint instead
  const gate = (title: string, page: ReactNode) =>
    missingFor(route.page, missing) ? <OutdatedNotice title={title} onUpdated={onUpdated} /> : page

  return (
    <DataContext value={data}>
      <SidebarLayout
        header={header}
        sidebar={sidebar}
        sidebarHidden={sidebarHidden}
        banner={outdated ? <OutdatedBanner missing={missing} onUpdated={onUpdated} /> : undefined}
        statusBar={
          <StatusBar data-testid="status-bar">
            <span className="inline-flex items-center gap-1.5" title={version ? `lhd ${version}` : undefined}>
              <span className="dot ok" aria-hidden />
              {t.statusRunning}
            </span>
            {settings.default_model && <span>{settings.default_model}</span>}
            {running > 0 && <span>{t.statusRunningTurns(running)}</span>}
            {figures.todayUsd !== null && <span>{t.statusToday(usd(figures.todayUsd))}</span>}
            {figures.facts !== null && <span className="push">{t.statusFacts(figures.facts)}</span>}
          </StatusBar>
        }
      >
        <ChatPage
          active={route.page === 'chat'}
          threadId={chatRoute.threadId}
          focusSeq={chatRoute.seq}
          newIn={chatRoute.newIn}
          archive={chatRoute.archive}
        />
        {(route.page === 'memory' || route.page === 'people') && (
          <MemoryPage
            highlight={route.factId ?? null}
            tab={route.page === 'people' ? 'people' : route.proposed ? 'proposed' : 'facts'}
            people={gate(t.memoryTabPeople, <PeoplePage embedded />)}
          />
        )}
        {route.page === 'settings' && <SettingsPage section={route.section} onUpdated={onUpdated} />}
        {route.page === 'today' && gate(t.navToday, <TodayPage />)}
        {route.page === 'inbox' && gate(t.navInbox, <InboxPage />)}
        {route.page === 'actions' && gate(t.navActions, <ActionsPage />)}
        {route.page === 'goals' && gate(g.title, <GoalsPage />)}
        {route.page === 'goal' && route.goalId && gate(g.title, <GoalPage id={route.goalId} />)}
        {route.page === 'projects' && gate(pj.nav, <ProjectsPage />)}
        {route.page === 'project' && route.workspaceId && gate(pj.nav, <ProjectPage id={route.workspaceId} />)}
        {route.page === 'person' && route.personId && gate(t.memoryTabPeople, <PersonPage id={route.personId} />)}
        {route.page === 'search' && <SearchPage query={route.query ?? ''} />}
        {route.page === 'review' && gate(rv.nav, <ReviewPage />)}
        {(route.page === 'system' || isExtended(route.page)) && (
          <SystemTabs tab={route.page === 'system' ? 'activity' : (route.page as ExtendedPage)}>
            {(route.page === 'activity' || route.page === 'system') && <ActivityPage />}
            {route.page === 'models' && <ModelsPage />}
            {route.page === 'permissions' && <PermissionsPage />}
            {route.page === 'mcp' && <McpLogPage />}
            {route.page === 'extensions' && <ExtensionsPage />}
            {route.page === 'memdebug' && <MemoryDebugPage />}
          </SystemTabs>
        )}
        {route.page === 'components' && (
          <Suspense fallback={null}>
            <ComponentsPage />
          </Suspense>
        )}
      </SidebarLayout>
      <CommandPalette open={paletteOpen} onOpenChange={setPaletteOpen} onRun={run} productivity={productivity} />
      <ModelChoiceDialog open={choosing} onOpenChange={setChoosing} />
    </DataContext>
  )
}

/**
 * A new chat: on a project page, or from a chat of a project, it starts in that project
 * (add-chat-organization; nav-v2 «⌘N inherits the project»).
 */
export function newChatFrom(r: Route, threads: Thread[] | null): Route {
  if (r.page === 'project' && r.workspaceId) return { page: 'chat', newIn: r.workspaceId }
  if (r.page === 'chat') {
    const ws = r.threadId ? threads?.find((th) => th.id === r.threadId)?.workspace_id : r.newIn
    if (ws) return { page: 'chat', newIn: ws }
  }
  return { page: 'chat' }
}

/** ⌘1…⌘7 as in prototype v2: Today, Inbox, Chat, Projects, Goals, Memory, (Система). */
const SCREEN_KEYS: Record<string, Page> = { '1': 'today', '2': 'inbox', '3': 'chat', '4': 'projects', '5': 'goals', '6': 'memory', '7': 'system' }

const isExtended = (p: Page): p is ExtendedPage => (EXTENDED_PAGES as readonly string[]).includes(p)

/** The sidebar item that stands for a page (nav-v2: people live in Memory, Extended screens in «Система»). */
function isCurrent(item: Page, page: Page): boolean {
  if (item === page) return true
  switch (item) {
    case 'goals':
      return page === 'goal'
    case 'projects':
      return page === 'project'
    case 'memory':
      return page === 'people' || page === 'person'
    case 'system':
      return isExtended(page)
    case 'today':
      return page === 'actions' || page === 'review'
    default:
      return false
  }
}
