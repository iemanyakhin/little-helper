// Wire types of the app commands (src-tauri/src/lib.rs, lh-proto) and the bridge to them.
// The webview never talks to lhd directly: everything goes through Tauri commands
// (desktop-app spec, Daemon connection boundary). Tests install a fake `window.__TAURI__`
// (src/testing/fake-tauri.ts) instead of mocking this module.

export interface Thread {
  id: string
  title: string | null
  status: string
  created_at: string
  updated_at: string
  /** Task project (outcome) the thread is linked to (composer-context). */
  project_id?: string | null
  /** Its outcome, for display. */
  project?: string | null
  /** Workspace project the thread is linked to directly (workspace-links). */
  workspace_id?: string | null
  /** Its name, for display. */
  workspace?: string | null
  /** Model used when a message names none (`/model`). */
  model?: string | null
  /** Pinned to the top of the list (add-chat-organization). */
  pinned?: boolean
  archived_at?: string | null
  deleted_at?: string | null
  /** `telegram` for the bot's day threads. */
  source?: string | null
  /** Model of the latest turn. */
  last_model?: string | null
  /** A search hit's text around the match. */
  snippet?: string | null
}

/** A reference the daemon resolves into the message's context (`@` chips). */
export interface ContextRef {
  kind: string
  id: string
}

export interface CommandInfo {
  name: string
  args?: string
  description: string
  module?: string
}

export interface ToolInfo {
  name: string
  description: string
  risk: 'read' | 'write' | 'external'
  module?: string
}

export interface ComposerCommands {
  commands: CommandInfo[]
  tools: ToolInfo[]
}

/** One `@` picker item; `gtd_context` is a filter for `/now`, not a reference. */
export interface ContextItem {
  kind: string
  id: string
  title: string
  subtitle?: string
  private?: boolean
  disabled?: boolean
  reason?: string
}

export interface ContextGroup {
  id: string
  title: string
  items: ContextItem[]
}

/** A committed journal event (`ThreadEvent`): `{seq, ts, type, ...fields}`. */
export interface ThreadEvent {
  seq: number
  ts?: string
  type: string
  turn_id?: string
  [field: string]: unknown
}

/** One item of the `follow` channel. */
export type StreamItem =
  | { event: ThreadEvent; delta?: undefined; reconnecting?: undefined }
  | { delta: { turn_id: string; text: string }; event?: undefined; reconnecting?: undefined }
  | { reconnecting: { error: string }; event?: undefined; delta?: undefined }

export type KeyState = 'ok' | 'missing' | 'not_needed' | 'signed_in' | 'signed_out'

export interface ProviderInfo {
  id: string
  protocol?: string
  models: string[]
  key: KeyState
  key_error?: string
  catalog?: { id: string; display_name: string }[] | null
}

export interface ModelList {
  providers: ProviderInfo[]
}

export interface SettingsView {
  default_model: string | null
  values?: Record<string, unknown>
  restart_required?: string[]
}

export interface DaemonStatus {
  running: boolean
  address?: string
  version?: string | null
  error?: string | null
  /** The daemon's API level (absent when it is not running). */
  api?: number | null
  /** Feature groups this build needs that the running service lacks. */
  missing?: string[]
  /** The running service is older than the app (`lh service update`). */
  outdated?: boolean
}

export interface Sent {
  thread: Thread
  seq: number
}

export type FactSource =
  | { type: 'manual' }
  | { type: 'thread'; thread_id: string; seq: number }
  | { type: 'mcp'; client: string }

export interface MemoryFact {
  id: string
  text: string
  kind: string
  entities: string[]
  scope?: string
  valid_from: string
  valid_to: string | null
  recorded_at?: string
  source: FactSource
  confidence?: number
  private: boolean
  pinned: boolean
  supersedes?: string | null
  superseded_by?: string | null
}

export interface MemoryCandidate {
  id: string
  text: string
  kind: string
  entities?: string[]
  private: boolean
  source: FactSource
  replaces?: string | null
  replaces_text?: string | null
  created_at?: string
}

export interface FactDetail {
  fact: MemoryFact
  history: MemoryFact[]
}

export interface ShortcutStatus {
  shortcut: string
  registered: boolean
  error: string | null
}

export interface ModuleItem {
  id: string
  title?: string
  part?: string | null
  active: boolean
}

export interface ModulePart {
  id: string
  title: string
  enabled: boolean
}

export interface ModuleInfo {
  id: string
  title: string
  description: string
  enabled: boolean
  parts: ModulePart[]
  screens: ModuleItem[]
  tools: ModuleItem[]
  jobs: ModuleItem[]
}

export interface ModuleList {
  modules: ModuleInfo[]
}

// ---- add-ui-modes ----

export type UiMode = 'simple' | 'extended'

export interface UsageTotals {
  turns: number
  input_tokens: number
  output_tokens: number
  cost_usd: number | null
}

export interface UsageReport {
  days: number
  from: string
  to: string
  models: (UsageTotals & { model: string })[]
  per_day: (UsageTotals & { date: string })[]
  total: UsageTotals
  unpriced: string[]
}

export interface TurnSummary {
  thread_id: string
  thread_title: string | null
  turn_id: string
  model: string
  started_at: string
  finished_at: string | null
  status: 'running' | 'finished' | 'failed' | 'stopped' | 'interrupted'
  error_class?: string
  error?: string
  tool_calls: number
  approvals: number
  input_tokens: number | null
  output_tokens: number | null
  cost_usd: number | null
}

export interface ActivityList {
  turns: TurnSummary[]
}

export interface ToolPermission {
  name: string
  risk: 'read' | 'write' | 'external'
  always_ask: boolean
  module?: string
  part?: string
  active: boolean
}

export interface ThreadGrant {
  thread_id: string
  thread_title: string | null
  tool: string
  granted_at: string
  seq: number
}

export interface PermissionsView {
  tools: ToolPermission[]
  grants: ThreadGrant[]
}

export interface McpAccess {
  time: string
  client: string
  tool: string
  query: string
  results: number
}

export type FactHit = MemoryFact & { current: boolean; score: number }

export interface SuggestedDate {
  text: string
  value?: string
  end?: string
  granularity?: string
  display?: string
  candidates?: string[]
  question?: string
}

export interface InboxItem {
  id: string
  text: string
  status: string
  source: { channel: string; ref?: string }
  created_at: string
  updated_at: string
  suggested_due?: SuggestedDate
}

export interface ClarifySuggestion {
  inbox_id: string
  kind: string
  next_action?: string
  project?: string
  context?: string
  due_phrase?: string
  due?: SuggestedDate
  waiting_on?: string
  energy?: string
  estimate_min?: number
  two_minute?: boolean
  reason?: string
  warnings?: string[]
  model: string
  created_at: string
  /** All parts when the item holds two or more actions (part 1 is also the flat fields). */
  parts?: ClarifyPart[]
  /** Words of the item are in no part (`warnings` quotes them): check before accepting. */
  incomplete?: boolean
}

/** One part of a split suggestion (add-clarify-split). */
export interface ClarifyPart {
  /** The fragment of the item text the part comes from. */
  text?: string
  kind: string
  next_action?: string
  project?: string
  context?: string
  due_phrase?: string
  due?: SuggestedDate
  waiting_on?: string
  energy?: string
  estimate_min?: number
  two_minute?: boolean
  reason?: string
  warnings?: string[]
}

/** Edits of one suggestion part on accept (`ClarifyEdit`; `due` is a phrase). */
export interface ClarifyEdit {
  kind?: string
  next_action?: string
  project?: string
  context?: string
  due?: string
  waiting_on?: string
  energy?: string
  estimate_min?: number
}

/** `AcceptRequest`: `edit` is part 1; `parts` edit single parts (1-based). */
export interface AcceptRequest {
  edit?: ClarifyEdit
  done?: boolean
  parts?: { part: number; edit?: ClarifyEdit; done?: boolean }[]
}

export interface ClarifyCard {
  item: InboxItem
  suggestion: ClarifySuggestion
}

export interface TaskItem {
  id: string
  title: string
  notes?: string
  status: string
  contexts: string[]
  project_id?: string
  energy?: string
  estimate_min?: number
  due?: SuggestedDate
  waiting_on?: string
  created_at: string
  updated_at: string
}

export interface Project {
  id: string
  outcome: string
  status: string
  created_at: string
  updated_at: string
  completed_at?: string
}

/** One ranked next action with the daemon's reasons (`GET /v1/now`). */
export interface RankedAction {
  item: TaskItem
  project?: Project
  reasons: string[]
}

export interface NowAnswer {
  now: string
  filters: { contexts?: string[]; time_min?: number; energy?: string; limit: number }
  actions: RankedAction[]
  total: number
  stalled_projects: Project[]
}

/** One calendar occurrence (`GET /v1/calendar/events`, spec: calendar-read). */
export interface CalendarEvent {
  calendar_id: string
  account_id: string
  calendar: string
  uid: string
  instance: string
  title: string
  location?: string
  /** RFC 3339 with the user's offset, or `YYYY-MM-DD` when `all_day`. */
  start: string
  /** RFC 3339 (exclusive), or the last day `YYYY-MM-DD` (inclusive) when `all_day`. */
  end: string
  all_day: boolean
  tz?: string
  /** `confirmed`, `tentative` or `cancelled`. */
  status: string
  busy: boolean
  recurring: boolean
}

/** A calendar source that failed; its cached data was used. */
export interface CalendarIssue {
  account_id: string
  code: string
  message: string
}

export interface CalendarEvents {
  zone: string
  from: string
  to: string
  events: CalendarEvent[]
  /** Some events come from a cache that could not be refreshed. */
  stale: boolean
  issues?: CalendarIssue[]
}

/** `calendar_today`: `events` is null when no calendar account is connected. */
export interface TodayCalendar {
  connected: boolean
  events: CalendarEvents | null
}

/** A stored daily brief (`GET /v1/briefs/today`, spec: daily-brief); `data` is not used here. */
export interface Brief {
  id: string
  date: string
  /** `scheduled` or `manual`. */
  trigger: string
  created_at: string
  tone: string
  /** `model` or `template`. */
  source: string
  model?: string
  fallback?: string
  text: string
}

/** Error of a rejected command: `not_running`, an API error code, or `failed`. */
export interface CmdError {
  code: string
  message: string
}

/** Commands, their arguments and results. */
export interface Commands {
  health: [undefined, DaemonStatus]
  install_service: [undefined, DaemonStatus]
  list_threads: [undefined, Thread[]]
  get_events: [{ threadId: string; after: number }, ThreadEvent[]]
  send_message: [
    {
      threadId: string | null
      text: string
      model: string | null
      toolHint?: string | null
      contextRefs?: ContextRef[]
    },
    Sent,
  ]
  create_thread: [{ text: string }, Thread]
  stop: [{ threadId: string }, boolean]
  resolve_approval: [{ threadId: string; callId: string; decision: WireDecision }, WireDecision]
  list_models: [undefined, ModelList]
  get_settings: [undefined, SettingsView]
  set_default_model: [{ model: string }, SettingsView]
  unfollow: [undefined, null]
  get_shortcut: [undefined, ShortcutStatus]
  set_shortcut: [{ shortcut: string }, ShortcutStatus]
  hide_quick: [undefined, null]
  open_in_main: [{ threadId: string }, null]
  choose_model: [undefined, null]
  memory_list: [undefined, MemoryFact[]]
  memory_get: [{ id: string }, FactDetail]
  memory_update: [{ id: string; update: FactUpdate }, MemoryFact]
  memory_forget: [{ id: string }, MemoryFact]
  memory_erase: [{ id: string }, { erased: string }]
  memory_candidates: [undefined, MemoryCandidate[]]
  memory_accept: [{ id: string; text: string | null }, MemoryFact]
  memory_reject: [{ id: string }, { rejected: string }]
  list_modules: [undefined, ModuleList]
  set_module: [{ id: string; part: string | null; enabled: boolean }, SettingsView]
  set_ui_mode: [{ mode: UiMode }, SettingsView]
  usage: [{ days: number }, UsageReport]
  activity: [{ limit: number }, ActivityList]
  permissions: [undefined, PermissionsView]
  revoke_grant: [{ threadId: string; tool: string }, { thread_id: string; tool: string; seq: number }]
  mcp_log: [{ limit: number }, McpAccess[]]
  memory_search: [{ q: string; limit: number; history: boolean }, FactHit[]]
  memory_reindex: [undefined, { facts: number }]
  inbox_list: [{ status: string }, InboxItem[]]
  inbox_suggestions: [undefined, ClarifyCard[]]
  inbox_clarify: [{ id: string }, ClarifyCard]
  inbox_accept: [{ id: string; request?: AcceptRequest }, { inbox: InboxItem; item?: TaskItem; items?: TaskItem[] }]
  inbox_reject: [{ id: string; part?: number }, { id: string }]
  task_complete: [{ id: string }, { item: TaskItem; project_stalled: boolean }]
  tasks_list: [{ status: string }, TaskItem[]]
  tasks_now: [{ limit: number | null; contexts?: string[] }, NowAnswer]
  calendar_today: [undefined, TodayCalendar]
  calendar_sync: [undefined, TodayCalendar]
  brief_today: [undefined, Brief | null]
  composer_commands: [undefined, ComposerCommands]
  composer_context: [{ q: string; model: string | null; threadId: string | null }, { groups: ContextGroup[] }]
  set_thread_project: [{ threadId: string; projectId: string | null }, Thread]
  set_thread_model: [{ threadId: string; model: string | null }, Thread]
  projects_list: [undefined, Project[]]
  inbox_capture: [{ text: string }, InboxItem]
  memory_propose: [{ threadId: string; text: string }, MemoryCandidate]
  inbox_delete: [{ id: string }, { id: string }]
  undo_action: [{ id: string }, UndoEntry]
  undo_list: [{ threadId?: string | null }, { entries: UndoEntry[] }]
  project_grants: [{ workspaceId: string }, { grants: ProjectGrant[] }]
  revoke_project_grant: [{ workspaceId: string; tool: string }, null]
  speech_status: [undefined, SpeechStatus]
  speech_speak: [{ text: string; source?: string | null; voice?: string | null; rate?: number | null }, SpeechStatus]
  speech_control: [{ action: 'pause' | 'resume' | 'stop' }, SpeechStatus]
  speech_voices: [undefined, VoiceList]
  speech_voice_download: [{ voice: string }, VoiceList]
}

/** What the daemon's speaker does (`GET /v1/speech`, change add-tts). */
export interface SpeechStatus {
  state: 'idle' | 'preparing' | 'playing' | 'paused'
  /** Who started the reading: `msg:<key>`, `say`, `settings`, `tool:<call>`. */
  source?: string | null
  paragraph: number
  paragraphs: number
  /** 0–1 of the whole text. */
  progress: number
  error?: string | null
}

/** Russian and English voices of this computer (`GET /v1/speech/voices`). */
export interface VoiceList {
  engine?: string | null
  /** «нет голоса: …» when nothing can speak. */
  unavailable?: string | null
  voices: { id: string; name: string; lang: string; engine?: 'piper' | 'system' }[]
  /** Neural voices that can be downloaded (change simplify-voice-ux). */
  catalog?: PiperVoice[]
  /** Bytes of the neural engine still to download with the first voice. */
  engine_bytes?: number
  /** What reads when the settings name no voice. */
  default_voice?: string | null
  default_voice_en?: string | null
}

/** A downloadable neural voice (`VoiceList.catalog`). */
export interface PiperVoice {
  id: string
  name: string
  lang: string
  gender: string
  bytes: number
  /** `missing`, `downloading`, `ready` or `failed`. */
  state: string
  downloaded: number
  total: number
  error?: string | null
}

/** One undoable action (`GET /v1/undo`, change undoable-actions). */
export interface UndoEntry {
  id: string
  thread_id: string
  turn_id: string
  call_id: string
  tool: string
  summary: string
  created_at: string
  expires_at: string
  undone_at?: string
}

/** A tool allowed in every conversation of a project (`allow_project`). */
export interface ProjectGrant {
  workspace_id: string
  tool: string
  granted_at: string
}

export type WireDecision = 'allow' | 'deny' | 'allow_thread' | 'allow_project'

export interface FactUpdate {
  text?: string
  kind?: string
  pinned?: boolean
  private?: boolean
}

export type Invoke = <C extends keyof Commands>(
  cmd: C,
  ...args: Commands[C][0] extends undefined ? [] : [Commands[C][0]]
) => Promise<Commands[C][1]>

interface Channel {
  onmessage: (item: StreamItem) => void
}

interface TauriGlobal {
  core: {
    invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>
    Channel: new () => Channel
  }
  event: { listen: (name: string, cb: (e: { payload: unknown }) => void) => Promise<() => void> }
}

function tauri(): TauriGlobal {
  const T = (window as unknown as { __TAURI__?: TauriGlobal }).__TAURI__
  if (!T) throw { code: 'no_app', message: 'Окно открыто вне приложения: нет связи со службой.' } satisfies CmdError
  return T
}

export const invoke: Invoke = (cmd, ...args) =>
  Promise.resolve().then(() => tauri().core.invoke(cmd, args[0] as Record<string, unknown> | undefined)) as never

/**
 * Follow a thread after `after` in this window (replaces the window's previous follow);
 * resolves once the daemon has subscribed it, so nothing sent afterwards is missed.
 */
export async function follow(threadId: string, after: number, onItem: (item: StreamItem) => void): Promise<void> {
  const T = tauri()
  const ch = new T.core.Channel()
  ch.onmessage = onItem
  await T.core.invoke('follow', { threadId, after, onEvent: ch })
}

export const unfollow = () => invoke('unfollow')

/** True inside the app (or a test that installed a fake bridge). */
export const inApp = () => Boolean((window as unknown as { __TAURI__?: unknown }).__TAURI__)
