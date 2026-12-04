// A fake of the app's Rust side (`window.__TAURI__`: the commands of src-tauri/src/lib.rs and
// a thread daemon behind them) for Vitest and Playwright. It keeps the daemon's rules that
// the screens rely on: journal seqs, replay after `after` on follow, approvals that wait,
// Stop, memory versioning (an edit closes the old version), replacing candidates, settings
// merge for modules. The model is scripted by the message text (see `script`).
//
// The function is self-contained (no imports, no outer references) so Playwright can pass it
// to `page.addInitScript(installFakeTauri, options)`.

export interface FakeOptions {
  /**
   * An older service (add-api-compat-check): health reports these feature groups missing, and
   * their commands fail with `service_outdated` as the Rust side maps the daemon's unknown route.
   */
  missing?: string[]
  /** Is the daemon running at start (false shows the service screen). */
  running?: boolean
  defaultModel?: string | null
  /** Milliseconds between scripted steps of a turn. */
  delay?: number
  facts?: { id?: string; text: string; kind?: string; source?: unknown; pinned?: boolean; private?: boolean }[]
  candidates?: {
    id: string
    text: string
    kind?: string
    source?: unknown
    replaces?: string | null
    replaces_text?: string | null
    private?: boolean
  }[]
  /** Threads with their journals, oldest first. */
  threads?: {
    id: string
    title: string
    project_id?: string
    workspace_id?: string
    events: { type: string; [k: string]: unknown }[]
    /** add-chat-organization */
    pinned?: boolean
    archived?: boolean
    source?: string
    model?: string
  }[]
  /** `ui.mode` in the daemon settings (absent: the key is not reported). */
  uiMode?: 'simple' | 'extended'
  /** `usage` result (default: an empty report). */
  usage?: Record<string, unknown>
  /** `mcp_log` entries, newest first. */
  mcpLog?: { time: string; client: string; tool: string; query: string; results: number }[]
  /** Inbox items (`status: inbox`) and suggestions by item id. */
  inbox?: { id: string; text: string; channel?: string; created_at?: string }[]
  suggestions?: Record<string, Record<string, unknown>>
  /** Task items (`status` defaults to `next`). */
  tasks?: { id: string; title: string; status?: string; contexts?: string[]; [k: string]: unknown }[]
  /** Active projects without a next action (`tasks_now` → `stalled_projects`). */
  stalledProjects?: { id: string; outcome: string }[]
  /** Is the "Productivity and goals" module on at start (default off, as in the daemon). */
  productivity?: boolean
  /**
   * Goals as `GET /v1/goals/{id}` returns them (missing fields filled in); check-ins recompute
   * key result and goal percents linearly as the daemon does. `proposal` is what
   * `goal_analyze` proposes.
   */
  goals?: Record<string, unknown>[]
  proposal?: Record<string, unknown>
  /** Part `goals` of the module (default on). */
  goalsPart?: boolean
  /**
   * `calendar_today`: absent means no account connected; `error` fails the read (a command
   * error with that code). Events are as `GET /v1/calendar/events` returns them; `uid`,
   * `calendar` and the other ids are filled in.
   */
  calendar?: {
    error?: string
    stale?: boolean
    issues?: { account_id: string; code: string; message: string }[]
    /** `people`: ids of known persons attending (what `people_meetings` answers for the event). */
    events?: { title: string; start: string; end: string; all_day?: boolean; location?: string; status?: string; people?: string[] }[]
  }
  /** Active task projects (composer project picker, `@` picker). */
  projects?: { id: string; outcome: string }[]
  /** `allow_project` grants (`project_grants`, change undoable-actions). */
  projectGrants?: { workspace_id: string; tool: string; granted_at: string }[]
  /** `brief_today` (absent: no brief yet). */
  brief?: { text: string; created_at: string; trigger?: string; source?: string; model?: string }
  /** Reminders as `GET /v1/reminders` returns them (missing fields filled in). */
  reminders?: { id?: string; text: string; due: string; kind?: string; status?: string; [k: string]: unknown }[]
  /**
   * The open weekly review at start (`review_current`); without it `review_start` builds one
   * from the fake's Inbox, tasks and stalled projects as the daemon's steps do.
   */
  review?: Record<string, unknown>
  /** `telegram_status` (default: a token, a bot, not paired). */
  telegram?: Record<string, unknown>
  /** `backup_status` (default: one commit, no remote). */
  backup?: Record<string, unknown>
  /**
   * Workspace projects as `GET /v1/workspaces/{id}` returns them (`WorkspaceDetail`; missing
   * fields filled in: an ok status, a clean git repo on `main`, empty lists).
   */
  workspaces?: Record<string, unknown>[]
  /** `templates_list` (default: the built-in general, documents, research and code). */
  templates?: { templates: Record<string, unknown>[]; projects_root: string }
  /**
   * Indexed documents for `search_query` (add-search-ui): each hit is a place with its locator;
   * a hit matches when one of its words starts with the first 4 letters of a query word.
   */
  files?: { path: string; kind: string; format?: string; projects?: string[]; hits: { locator: string; label: string; text: string }[] }[]
  /** `index_status` fields (default: idle, the files above, one folder per file's parent). */
  index?: Record<string, unknown>
  /** Installed skills (`skills_list`, add-skills-registry); `skills_import` of `claude` adds `claude-skill`. */
  skills?: Record<string, unknown>[]
  /** MCP servers (`mcp_servers`, add-mcp-client) with their tools under `toolList`. */
  mcpServers?: Record<string, unknown>[]
  /** `routing_view` (add-model-routing). */
  routing?: Record<string, unknown>
  /**
   * People (add-people-v0): entities with their page parts (`emails`, `facts`, `interactions`,
   * `waiting`, `upcoming`); last contact and contact count are computed from the interactions
   * against `peopleToday` as the daemon does. Missing fields are filled in.
   */
  people?: { id: string; name: string; kind?: string; aliases?: string[]; private?: boolean; [k: string]: unknown }[]
  /** Pending capture proposals (`people_proposals`). */
  peopleProposals?: Record<string, unknown>[]
  /** The daemon's today for people (default `2026-12-03`). */
  peopleToday?: string
  /**
   * First run (add-onboarding-wizard): the wizard opens by itself. Default: the app was set up
   * already (the wizard's «done» flag is set before the page loads).
   */
  firstRun?: boolean
  /** Secret accounts present in the daemon's store (`secrets_presence`; default none). */
  secrets?: string[]
  /** ChatGPT sign-in: signed in at start; a login fails with this error instead of signing in. */
  chatgpt?: { signedIn?: boolean; fail?: string; email?: string }
  /** A service definition exists (`service_info`; default: as `running`). */
  installed?: boolean
  /**
   * Reading aloud (add-tts): the fake speaker never makes a sound; each paragraph "plays" for
   * `paragraphMs` (default 1500). `unavailable` answers like a Linux without espeak-ng.
   */
  speech?: {
    unavailable?: string
    voices?: { id: string; name: string; lang: string }[]
    paragraphMs?: number
    /** Natural voices already downloaded (`piper:<id>`). */
    piperReady?: string[]
  }
  /**
   * Voice input (add-voice-input): the speech model state (default `ready`; a download takes
   * three status polls), the recognized text (default «Позвонить Ивану послезавтра в 10»), or
   * an error code for `stt_transcribe`.
   */
  stt?: { model?: 'missing' | 'ready' | 'failed'; text?: string; error?: string }
  /**
   * The fake microphone (`window.__LH_FAKE_RECORDER__`): `deny` rejects like a refused macOS
   * prompt; levels are reported while recording. `micExplained` (default true) is the flag set
   * after the explanation screen.
   */
  recorder?: { deny?: boolean; levels?: number[]; thenSilence?: boolean }
  micExplained?: boolean
  /** «Отправлять сразу» (`voice_input.auto_send`) on. */
  voiceAutoSend?: boolean
  /**
   * Plans (change add-gantt) by `<scope>:<id>` as `GET /v1/plan` returns them; a missing one is
   * empty. Changes edit the stored view (a move shifts start, end and due) and are undoable.
   */
  plans?: Record<string, Record<string, unknown>>
  /** `flows_get` (change add-reflection-sankey) as `GET /v1/flows` returns it. */
  flows?: Record<string, unknown>
}

export interface FakeHandle {
  calls: [string, unknown][]
  emit(name: string, payload: unknown): void
  reminders: Map<string, Record<string, unknown>>
  goalNudges: Map<string, Record<string, unknown>>
  review: Record<string, unknown> | null
  facts: Map<string, Record<string, unknown>>
  candidates: Map<string, Record<string, unknown>>
  settings: { default_model: string | null; values: Record<string, unknown> }
  threads: Map<
    string,
    {
      id: string
      title: string
      created_at: string
      updated_at: string
      status: string
      project_id?: string | null
      project?: string | null
      workspace_id?: string | null
      workspace?: string | null
      model?: string | null
      pinned?: boolean
      archived_at?: string | null
      deleted_at?: string | null
      source?: string | null
      last_model?: string | null
      snippet?: string | null
    }
  >
  events: Map<string, Record<string, unknown>[]>
  running: boolean
  inbox: Map<string, Record<string, unknown>>
  suggestions: Map<string, Record<string, unknown>>
  tasks: Map<string, Record<string, unknown>>
  /** Workspace project details by id. */
  workspaces: Map<string, Record<string, unknown>>
  /** People entities by id (merged ones stay here with `merged_into`). */
  people: Map<string, Record<string, unknown>>
  /** Secret accounts present (values are never kept). */
  secrets: Set<string>
  /** Telegram state behind `telegram_status` (tests pair the phone with `paired: true`). */
  telegram: Record<string, unknown>
  /** Feature groups the running service lacks (emptied by `update_service`). */
  missing: string[]
  /** The speaker's status (add-tts) and every reading started, in order. */
  speech: Record<string, unknown>
  spoken: { text: string; source: string | null; voice: string | null; rate: number | null }[]
  /** Speech model state and the recordings the fake microphone made (add-voice-input). */
  stt: { state: string; downloaded: number; text: string; error: string | null }
  recorder: { started: number; stopped: number; cancelled: number }
}

export function installFakeTauri(opts: FakeOptions = {}) {
  const w = window as unknown as Record<string, unknown>
  const delay = opts.delay ?? 5
  const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))
  let clock = Date.parse('2026-11-01T10:00:00Z')
  const now = () => new Date((clock += 60_000)).toISOString()
  let n = 0
  const id = (p: string) => `${p}${++n}`
  const err = (code: string, message: string) => ({ code, message })
  try {
    if (opts.firstRun) localStorage.removeItem('lh.onboarding.done')
    else localStorage.setItem('lh.onboarding.done', '1')
  } catch {
    // no storage: the wizard decides from the state
  }
  const secrets = new Set<string>(opts.secrets ?? [])
  const chatgpt = { signedIn: opts.chatgpt?.signedIn ?? false, login: 'idle', error: null as string | null }
  let installed = opts.installed ?? opts.running ?? true
  const tg: Record<string, unknown> = {
    enabled: true,
    token_set: true,
    bot: { id: 1, username: 'little_helper_bot' },
    bot_error: null,
    paired: false,
    owner: null,
    pairing_pending: false,
    polling: true,
    last_error: null,
    ...opts.telegram,
  }

  const STT_TOTAL = 487_601_967
  const stt = {
    state: (opts.stt?.model ?? 'ready') as string,
    downloaded: opts.stt?.model === 'ready' || !opts.stt?.model ? STT_TOTAL : 0,
    text: opts.stt?.text ?? 'Позвонить Ивану послезавтра в 10',
    error: opts.stt?.error ?? null,
  }
  const sttStatus = () => {
    if (stt.state === 'downloading') {
      stt.downloaded = Math.min(STT_TOTAL, stt.downloaded + Math.ceil(STT_TOTAL / 3))
      if (stt.downloaded >= STT_TOTAL) stt.state = 'ready'
    }
    return {
      model: 'small',
      state: stt.state,
      downloaded: stt.downloaded,
      total: STT_TOTAL,
      error: stt.state === 'failed' ? 'https://huggingface.co/…: HTTP 503' : null,
      loaded: false,
      dir: '/Users/me/Library/Caches/Little Helper/stt',
      models: [{ id: 'small', bytes: STT_TOTAL, ready: stt.state === 'ready' }],
    }
  }
  const rec = { started: 0, stopped: 0, cancelled: 0 }
  try {
    if (opts.micExplained === false) localStorage.removeItem('lh.voice.explained')
    else localStorage.setItem('lh.voice.explained', '1')
  } catch {
    // no storage
  }
  w.__LH_FAKE_RECORDER__ = {
    start(onLevel: (l: number) => void) {
      if (opts.recorder?.deny) {
        const e = new Error('Permission denied')
        e.name = 'NotAllowedError'
        return Promise.reject(e)
      }
      rec.started++
      const levels = opts.recorder?.levels ?? [0.2, 0.7, 0.4, 0.9]
      let i = 0
      onLevel(levels[0])
      // `thenSilence`: the levels once, then a quiet room (hands-free dictation ends by itself)
      const next = () => (opts.recorder?.thenSilence && i >= levels.length - 1 ? 0.016 : levels[++i % levels.length])
      const timer = setInterval(() => onLevel(next()), 50)
      return Promise.resolve({
        stop() {
          clearInterval(timer)
          rec.stopped++
          // a tiny WAV header: the fake service does not read it
          return Promise.resolve({ audio: new Uint8Array([82, 73, 70, 70, 0, 0, 0, 0]), mime: 'audio/wav' })
        },
        cancel() {
          clearInterval(timer)
          rec.cancelled++
        },
      })
    },
  }

  const calls: [string, unknown][] = []
  const listeners = new Map<string, Set<(e: { payload: unknown }) => void>>()
  const threads: FakeHandle['threads'] = new Map()
  const events: FakeHandle['events'] = new Map()
  const facts: FakeHandle['facts'] = new Map()
  const candidates: FakeHandle['candidates'] = new Map()
  const settings: FakeHandle['settings'] = {
    default_model: opts.defaultModel === undefined ? 'fake/echo' : opts.defaultModel,
    values: {
      modules: { productivity: { enabled: opts.productivity ?? false, goals: opts.goalsPart ?? true, weekly_review: true } },
    },
  }
  if (opts.uiMode) settings.values.ui = { mode: opts.uiMode }
  if (opts.voiceAutoSend) settings.values.voice_input = { auto_send: true }
  const inbox: FakeHandle['inbox'] = new Map()
  const suggestions: FakeHandle['suggestions'] = new Map()
  const tasks: FakeHandle['tasks'] = new Map()
  const reminders: FakeHandle['reminders'] = new Map()
  for (const r of opts.reminders ?? []) {
    const rid = r.id ?? `rm-${reminders.size + 1}`
    reminders.set(rid, { kind: 'explicit', status: 'scheduled', created_at: '2026-11-01T10:00:00+03:00', deliveries: [], ...r, id: rid })
  }
  const goalNudges: FakeHandle['goalNudges'] = new Map()
  // ---- workspace projects (add-projects): details by id, templates ----
  const workspaces: FakeHandle['workspaces'] = new Map()
  const wsDetail = (x: Record<string, unknown>) => {
    const w = (x.workspace as Record<string, unknown>) ?? {}
    const wid = (w.id as string) ?? `ws-${workspaces.size + 1}`
    return {
      policy: { privacy: 'normal', default_model: 'auto' },
      skills: [],
      git: { repo: true, branch: 'main', clean: true, changed: 0 },
      facts: [],
      outcomes: [],
      goals: [],
      threads: [],
      post_create: [],
      ...x,
      workspace: {
        id: wid,
        name: 'Проект',
        path: `/Users/me/Projects/${wid}`,
        created_at: '2026-12-01T09:00:00Z',
        status: 'ok',
        memory_scope: `project:${wid}`,
        ...w,
      },
    }
  }
  for (const x of opts.workspaces ?? []) {
    const d = wsDetail(x)
    workspaces.set(d.workspace.id, d)
  }
  const templates = opts.templates ?? {
    projects_root: '/Users/me/Projects',
    templates: [
      { name: 'general', source: 'builtin', description: 'Пустой проект: AGENTS.md и память', variables: [], skills: [], post_create: [] },
      {
        name: 'documents',
        source: 'builtin',
        description: 'Документы и отчёты: черновики, источники, итог',
        variables: [{ name: 'author', prompt: 'Автор', default: 'Я' }],
        skills: [],
        post_create: [],
        suggested_location: '~/Documents/Little Helper',
      },
      {
        name: 'research',
        source: 'builtin',
        description: 'Исследование: вопросы, заметки, выводы',
        variables: [],
        skills: [],
        post_create: [],
        suggested_location: '~/Documents/Little Helper',
      },
      {
        name: 'code',
        source: 'builtin',
        description: 'Программный проект с git',
        variables: [{ name: 'language', prompt: 'Язык', default: 'rust' }],
        skills: [],
        post_create: ['cargo init --vcs none'],
      },
    ],
  }
  const wsOf = (wid: unknown) => {
    const d = workspaces.get(String(wid)) ?? [...workspaces.values()].find((x) => (x.workspace as Record<string, unknown>).name === wid)
    if (!d) throw err('not_found', `no workspace ${String(wid)}`)
    return d as Record<string, unknown> & { workspace: Record<string, unknown>; outcomes: Record<string, unknown>[]; post_create: string[] }
  }
  // ---- goals (progress as the daemon computes it: linear, clamped, mean of key results) ----
  type Rec = Record<string, unknown> & { [k: string]: any } // eslint-disable-line @typescript-eslint/no-explicit-any
  const goals = new Map<string, Rec>()
  const recompute = (d: Rec) => {
    const fr: number[] = []
    for (const k of d.key_results as Rec[]) {
      let f: number | undefined
      if (k.kind === 'milestone') f = k.done ? 1 : 0
      else if (typeof k.target === 'number') {
        const st = k.start ?? 0
        const cur = k.current ?? st
        f = k.target === st ? (cur >= k.target ? 1 : 0) : Math.min(1, Math.max(0, (cur - st) / (k.target - st)))
      }
      k.fraction = f
      k.percent = f === undefined ? undefined : Math.round(f * 100)
      if (f !== undefined) fr.push(f)
    }
    const p = d.progress as Rec
    p.percent = fr.length ? Math.round((fr.reduce((a, b) => a + b, 0) / fr.length) * 100) : p.percent
    if (typeof p.expected_percent === 'number' && typeof p.percent === 'number')
      p.schedule = p.percent < p.expected_percent - 5 ? 'behind' : 'on_track'
    p.needs_next_action = !d.next_action
    return d
  }
  const goalDetail = (x: Rec): Rec => {
    const gid = (x.id as string) ?? (x.goal as Rec | undefined)?.id ?? id('goal-')
    const goal: Rec = {
      id: gid,
      title: x.title ?? '',
      level: 'year',
      area: 'personal',
      framework: 'project_planning',
      status: 'active',
      start_date: '2026-12-01',
      project_ids: [],
      if_then: [],
      created_at: '2026-12-01T09:00:00Z',
      updated_at: '2026-12-01T09:00:00Z',
      ...((x.goal as Rec) ?? {}),
    }
    const d: Rec = {
      framework_title: x.framework_title ?? 'Планирование проекта',
      key_results: ((x.key_results as Rec[]) ?? []).map((k, i) => ({
        id: `kr-${gid}-${i}`,
        goal_id: gid,
        kind: 'metric',
        done: false,
        history: [],
        position: i,
        ...k,
      })),
      next_action: x.next_action,
      projects: [],
      checkins: [],
      analyses: (x.analyses as Rec[]) ?? [],
      reflections: (x.reflections as Rec[]) ?? [],
      reflection_questions: (x.reflection_questions as string[]) ?? ['Что сделано с прошлой рефлексии?', 'Что мешало?'],
      goal,
      progress: {
        source: 'key_results',
        schedule: 'no_target',
        stalled: false,
        last_movement: '2026-12-01',
        days_without_movement: 0,
        needs_next_action: !x.next_action,
        actions_done: 0,
        actions_total: 0,
        review_rrule: 'FREQ=WEEKLY;BYDAY=FR',
        next_reflection: '2026-12-04',
        reflection_due: false,
        ...((x.progress as Rec) ?? {}),
      },
    }
    return recompute(d)
  }
  for (const x of opts.goals ?? []) {
    const d = goalDetail(x as Rec)
    goals.set(d.goal.id, d)
  }
  const goalOf = (gid: unknown) => {
    const d = goals.get(String(gid))
    if (!d) throw { code: 'not_found', message: `goal ${String(gid)} not found` }
    return d
  }
  const goalsGate = () => {
    const pr = (settings.values.modules as Rec).productivity as Rec
    if (!pr.enabled || pr.goals === false) throw { code: 'module_disabled', message: 'goals are off' }
  }
  for (const i of opts.inbox ?? [])
    inbox.set(i.id, {
      id: i.id,
      text: i.text,
      status: 'inbox',
      source: { channel: i.channel ?? 'app' },
      created_at: i.created_at ?? '2026-11-01T09:00:00Z',
      updated_at: i.created_at ?? '2026-11-01T09:00:00Z',
      attachments: [],
    })
  for (const [k, v] of Object.entries(opts.suggestions ?? {}))
    suggestions.set(k, { inbox_id: k, kind: 'action', model: 'fake/echo', created_at: '2026-11-01T09:00:00Z', ...v })
  for (const x of opts.tasks ?? [])
    tasks.set(x.id, { status: 'next', contexts: [], created_at: '2026-11-01T09:00:00Z', updated_at: '2026-11-01T09:00:00Z', ...x })
  let shortcut = { shortcut: 'Alt+Shift+Space', registered: true, error: null as string | null }
  let follower: { threadId: string; ch: { onmessage: (i: unknown) => void } } | null = null
  const turns = new Map<string, { stop: boolean; allowThread: Set<string>; thread: string }>()
  const waiting = new Map<string, (d: string) => void>()

  // ---- facts with versions (as lhd: an edit supersedes; history = the chain) ----
  const fact = (text: string, extra: Record<string, unknown> = {}) => {
    const f: Record<string, unknown> = {
      id: id('f'),
      text,
      kind: 'fact',
      entities: [],
      scope: 'personal',
      valid_from: now(),
      valid_to: null,
      source: { type: 'manual' },
      private: false,
      pinned: false,
      supersedes: null,
      superseded_by: null,
      ...extra,
    }
    facts.set(f.id as string, f)
    return f
  }
  const supersede = (old: Record<string, unknown>, text: string, extra: Record<string, unknown> = {}) => {
    const f = fact(text, { kind: old.kind, pinned: old.pinned, private: old.private, supersedes: old.id, ...extra })
    old.valid_to = f.valid_from
    old.superseded_by = f.id
    return f
  }
  const history = (fid: string) => {
    let f = facts.get(fid)!
    while (f.supersedes) f = facts.get(f.supersedes as string)!
    const out = [f]
    while (f.superseded_by) out.push((f = facts.get(f.superseded_by as string)!))
    return out
  }
  for (const f of opts.facts ?? []) {
    const { id: fid, ...rest } = f
    const made = fact(f.text, rest)
    if (fid) {
      facts.delete(made.id as string)
      made.id = fid
      facts.set(fid, made)
    }
  }
  for (const c of opts.candidates ?? [])
    candidates.set(c.id, { kind: 'fact', private: false, entities: [], source: { type: 'manual' }, created_at: now(), ...c })

  // ---- threads and journal ----
  const push = (threadId: string, ev: Record<string, unknown>) => {
    const list = events.get(threadId)!
    const e = { seq: list.length + 1, ts: now(), ...ev }
    list.push(e)
    const th = threads.get(threadId)!
    th.updated_at = e.ts
    // thread status as the daemon reports it in list_threads
    if (ev.type === 'approval_requested') th.status = 'waiting_approval'
    else if (ev.type === 'approval_resolved' || ev.type === 'turn_started') th.status = 'running'
    else if (['turn_finished', 'turn_failed', 'turn_stopped'].includes(ev.type as string)) th.status = 'idle'
    // writing in an archived thread brings it back; the list shows the last turn's model
    if (ev.type === 'user_message') th.archived_at = null
    if (ev.type === 'turn_started' && typeof ev.model === 'string') th.last_model = ev.model
    deliver(threadId, { event: e })
    return e
  }
  const deliver = (threadId: string, item: unknown) => {
    const f = follower
    if (f && f.threadId === threadId) setTimeout(() => f.ch.onmessage(item), 0)
  }
  const createThread = (title: string) => {
    const t = { id: id('th'), title, status: 'idle', created_at: now(), updated_at: '' }
    t.updated_at = t.created_at
    threads.set(t.id, t)
    events.set(t.id, [])
    return t
  }
  // GET /v1/threads with filters, as the daemon answers it (add-chat-organization)
  const fold = (x: string) => x.toLowerCase().replaceAll('ё', 'е')
  const queryThreads = (q: Record<string, unknown>) => {
    const words = fold(String(q.q ?? '')).split(/\s+/).filter(Boolean)
    return [...threads.values()]
      .filter((t) => (q.deleted ? Boolean(t.deleted_at) : !t.deleted_at && Boolean(t.archived_at) === Boolean(q.archived)))
      .filter((t) => !q.project || (q.project === 'none' ? !t.workspace_id : t.workspace_id === q.project))
      .sort((x, y) => Number(Boolean(y.pinned)) - Number(Boolean(x.pinned)) || (x.updated_at < y.updated_at ? 1 : -1))
      .flatMap((t) => {
        if (!words.length) return [{ ...t, snippet: null }]
        const texts = (events.get(t.id) ?? []).filter((e) => e.type === 'user_message' || e.type === 'assistant_message').map((e) => String(e.text ?? ''))
        const all = [t.title ?? '', ...texts].map(fold)
        if (!words.every((w) => all.some((x) => x.includes(w)))) return []
        const hit = texts.find((x) => words.some((w) => fold(x).includes(w)))
        return [{ ...t, snippet: hit ?? null }]
      })
  }
  // threads a workspace fixture lists in its detail are threads of that project
  const detailThreads = () => {
    for (const d of workspaces.values()) {
      const w = d.workspace as { id: string; name: string }
      for (const t of (d.threads as { id: string; title?: string; updated_at?: string }[] | undefined) ?? []) {
        if (threads.has(t.id)) continue
        const at = t.updated_at ?? now()
        threads.set(t.id, { id: t.id, title: t.title ?? '', status: 'idle', created_at: at, updated_at: at, workspace_id: w.id, workspace: w.name })
        events.set(t.id, [])
      }
    }
  }
  const threadsChanged = () => {
    for (const cb of listeners.get('threads-changed') ?? []) setTimeout(() => cb({ payload: 0 }), 0)
  }
  for (const t of opts.threads ?? []) {
    const th = createThread(t.title)
    threads.delete(th.id)
    events.delete(th.id)
    th.id = t.id
    if (t.project_id) {
      const p = (opts.projects ?? []).find((x) => x.id === t.project_id)
      Object.assign(th, { project_id: t.project_id, project: p?.outcome ?? null })
    }
    if (t.workspace_id) {
      const ws = workspaces.get(t.workspace_id)?.workspace as { name?: string } | undefined
      Object.assign(th, { workspace_id: t.workspace_id, workspace: ws?.name ?? null })
    }
    if (t.pinned) Object.assign(th, { pinned: true })
    if (t.source) Object.assign(th, { source: t.source })
    if (t.model) Object.assign(th, { model: t.model, last_model: t.model })
    threads.set(t.id, th)
    events.set(t.id, [])
    for (const e of t.events) push(t.id, e)
    if (t.archived) Object.assign(th, { archived_at: th.updated_at })
  }
  detailThreads()

  // ---- the scripted model ----
  async function stream(threadId: string, turnId: string, text: string, step = delay) {
    const parts = text.match(/.{1,6}/gsu) ?? [text]
    let sent = ''
    for (const p of parts) {
      if (turns.get(turnId)!.stop) return { stopped: true, sent }
      await sleep(step)
      sent += p
      deliver(threadId, { delta: { turn_id: turnId, text: p } })
    }
    return { stopped: false, sent }
  }

  async function toolWithApproval(
    threadId: string,
    turnId: string,
    tool: string,
    args: Record<string, unknown>,
    risk: string,
    details: string | null,
  ) {
    const callId = id('call')
    push(threadId, { type: 'tool_call', turn_id: turnId, call_id: callId, tool, args })
    let decision = 'allow'
    if (!turns.get(turnId)!.allowThread.has(tool)) {
      await sleep(delay)
      push(threadId, {
        type: 'approval_requested',
        turn_id: turnId,
        call_id: callId,
        tool,
        args,
        risk,
        ...(details ? { details } : {}),
      })
      decision = await new Promise<string>((r) => waiting.set(callId, r))
      push(threadId, { type: 'approval_resolved', turn_id: turnId, call_id: callId, tool, decision })
    }
    if (turns.get(turnId)!.stop) return 'stopped'
    await sleep(delay)
    const denied = decision === 'deny'
    push(threadId, {
      type: 'tool_result',
      turn_id: turnId,
      call_id: callId,
      tool,
      content: denied ? 'the user denied this call' : 'ok',
      is_error: denied,
      duration_ms: 12,
    })
    return decision
  }

  async function runTurn(threadId: string, text: string, model: string | null) {
    const turnId = id('turn')
    const prev = [...turns.values()].find((x) => x.allowThread.size && x.thread === threadId)
    const turn = { stop: false, allowThread: new Set<string>(prev?.allowThread ?? []), thread: threadId }
    turns.set(turnId, turn)
    threads.get(threadId)!.status = 'running'
    await sleep(delay)
    push(threadId, { type: 'turn_started', turn_id: turnId, model: model ?? settings.default_model, user_seq: 1 })
    let answer = `Ответ: ${text}`
    let step = delay
    const lower = text.toLowerCase()
    try {
      if (lower.includes('ошибк')) {
        await sleep(delay)
        push(threadId, { type: 'turn_failed', turn_id: turnId, class: 'auth', message: 'no key for fake' })
        return
      }
      if (lower.includes('шарик') || lower.includes('памят')) {
        const ids = [...facts.values()].filter((f) => !f.valid_to).map((f) => f.id as string).slice(0, 2)
        push(threadId, { type: 'memory_context', turn_id: turnId, fact_ids: ids })
        answer = 'Шарик любит морковку.'
      }
      if (lower.includes('файл')) {
        const d = await toolWithApproval(
          threadId,
          turnId,
          'fs_write',
          { path: 'notes/plan.md', content: 'план' },
          'write',
          '--- a/notes/plan.md\n+++ b/notes/plan.md\n@@ -1 +1 @@\n-старый план\n+план\n',
        )
        if (d === 'stopped') throw new Error('stopped')
        answer = d === 'deny' ? 'Не стал менять файл.' : 'Готово: файл записан.'
        if (d === 'allow_thread') turn.allowThread.add('fs_write')
      }
      if (lower.includes('запомни')) {
        const d = await toolWithApproval(threadId, turnId, 'memory_remember', { text: 'Не пьёт кофе', kind: 'preference' }, 'write', null)
        answer = d === 'deny' ? 'Не запомнил.' : 'Запомнил.'
      }
      if (lower.includes('медленно')) {
        answer = 'Это длинный ответ, который пишется медленно, чтобы его можно было остановить. '.repeat(4)
        step = Math.max(delay, 40)
      }
      const r = await stream(threadId, turnId, answer, step)
      if (r.stopped || turn.stop) {
        if (r.sent) push(threadId, { type: 'assistant_message', turn_id: turnId, text: r.sent, partial: true })
        push(threadId, { type: 'turn_stopped', turn_id: turnId })
        return
      }
      push(threadId, { type: 'assistant_message', turn_id: turnId, text: answer, partial: false })
      push(threadId, { type: 'turn_finished', turn_id: turnId, stop_reason: 'end_turn', usage: {} })
      if (lower.includes('запомни')) {
        candidates.set('cand-new', {
          id: 'cand-new',
          text: 'Любит чай',
          kind: 'preference',
          private: false,
          entities: [],
          source: { type: 'thread', thread_id: threadId, seq: 1 },
          created_at: now(),
        })
      }
    } catch {
      push(threadId, { type: 'turn_stopped', turn_id: turnId })
    } finally {
      threads.get(threadId)!.status = 'idle'
      turns.get(turnId)!.stop = true
    }
  }

  const modules = () => {
    const p = (settings.values.modules as Record<string, Record<string, boolean>>).productivity
    const part = (k: string) => p.enabled && p[k] !== false
    return {
      modules: [
        {
          id: 'productivity',
          title: 'Продуктивность и цели',
          description: 'Входящие, следующие действия, цели и еженедельный обзор.',
          enabled: p.enabled,
          parts: [
            { id: 'goals', title: 'Цели', enabled: p.goals !== false },
            { id: 'weekly_review', title: 'Еженедельный обзор', enabled: p.weekly_review !== false },
          ],
          screens: [
            { id: 'inbox', title: 'Входящие', active: p.enabled },
            { id: 'goals', title: 'Цели', part: 'goals', active: part('goals') },
          ],
          tools: [{ id: 'inbox_add', active: p.enabled }],
          jobs: [{ id: 'weekly_review', part: 'weekly_review', active: part('weekly_review') }],
        },
      ],
    }
  }

  // ---- add-ui-modes: activity, permissions and search folded from the fake's state ----
  const TOOLS = [
    { name: 'fs_write', risk: 'write', always_ask: false, active: true },
    { name: 'inbox_add', risk: 'write', always_ask: false, module: 'productivity', active: false },
    { name: 'memory_remember', risk: 'write', always_ask: false, active: true },
    { name: 'memory_search', risk: 'read', always_ask: false, active: true },
    { name: 'settings_change', risk: 'write', always_ask: true, active: true },
    { name: 'time_now', risk: 'read', always_ask: false, active: true },
  ]
  const grantsOf = (threadId: string) => {
    const out: { tool: string; seq: number; ts: string }[] = []
    for (const e of events.get(threadId) ?? []) {
      if (e.type === 'approval_resolved' && e.decision === 'allow_thread' && !out.some((g) => g.tool === e.tool))
        out.push({ tool: e.tool as string, seq: e.seq as number, ts: e.ts as string })
      if (e.type === 'grant_revoked') out.splice(0, out.length, ...out.filter((g) => g.tool !== e.tool))
    }
    return out
  }
  const activity = () => {
    const out: Record<string, unknown>[] = []
    for (const [tid, list] of events) {
      const title = threads.get(tid)?.title ?? null
      for (const e of list) {
        if (e.type !== 'turn_started') continue
        const mine = list.filter((x) => x.turn_id === e.turn_id)
        const end = mine.find((x) => ['turn_finished', 'turn_failed', 'turn_stopped'].includes(x.type as string))
        const usage = (end?.usage ?? {}) as { input_tokens?: number; output_tokens?: number }
        out.push({
          thread_id: tid,
          thread_title: title,
          turn_id: e.turn_id,
          model: e.model,
          started_at: e.ts,
          finished_at: end?.ts ?? null,
          status: !end ? 'running' : end.type === 'turn_finished' ? 'finished' : end.type === 'turn_failed' ? 'failed' : 'stopped',
          ...(end?.type === 'turn_failed' ? { error_class: end.class, error: end.message } : {}),
          tool_calls: mine.filter((x) => x.type === 'tool_call').length,
          approvals: mine.filter((x) => x.type === 'approval_requested').length,
          input_tokens: usage.input_tokens ?? null,
          output_tokens: usage.output_tokens ?? null,
          cost_usd: null,
        })
      }
    }
    return out.sort((a, b) => ((a.started_at as string) < (b.started_at as string) ? 1 : -1))
  }

  // A review as the daemon's steps build it (labels from lh-core i18n `review.*`).
  const buildReview = (): Rec => {
    let pid = 0
    const prop = (kind: string, label: string, extra: Rec = {}) => ({ id: String(++pid), kind, label, status: 'pending', ...extra })
    const d7 = new Date(Date.now() + 7 * 86_400_000)
    const p2 = (k: number) => String(k).padStart(2, '0')
    const week = `${d7.getFullYear()}-${p2(d7.getMonth() + 1)}-${p2(d7.getDate())}`
    const items = [...tasks.values()]
    const inboxItems = [...inbox.values()].filter((i) => i.status === 'inbox')
    const next = items.filter((i) => (i.status ?? 'next') === 'next')
    const waiting = items.filter((i) => i.status === 'waiting')
    const someday = items.filter((i) => i.status === 'someday')
    const stalled = opts.stalledProjects ?? []
    const pr = (settings.values.modules as Rec).productivity as Rec
    const steps: Rec[] = [
      {
        id: 'inbox',
        title: 'Входящие',
        question: inboxItems.length ? 'Разберём «Входящие» до нуля?' : '«Входящие» пусты.',
        entries: inboxItems.map((i) => ({ kind: 'inbox', id: i.id, title: i.text })),
      },
      {
        id: 'actions',
        title: 'Действия: просрочено и срок на неделе',
        question: next.length ? 'Что из этого сделано, что перенести, что снять?' : 'Здесь всё в порядке.',
        entries: next.map((i) => ({
          kind: 'item',
          id: i.id,
          title: i.title,
          detail: (i.due as Rec | undefined)?.display ? `срок ${(i.due as Rec).display}` : undefined,
          proposals: [prop('complete', 'Сделано'), prop('defer', `Перенести на ${week}`, { date: week }), prop('drop', 'Снять')],
        })),
      },
      {
        id: 'waiting',
        title: 'Ожидаю',
        question: waiting.length ? 'От кого пора получить ответ?' : 'Здесь всё в порядке.',
        entries: waiting.map((i) => ({
          kind: 'item',
          id: i.id,
          title: i.title,
          detail: i.waiting_on ? `ждём: ${i.waiting_on}` : undefined,
          proposals: [prop('complete', 'Получено')],
        })),
      },
      {
        id: 'projects',
        title: 'Проекты без следующего действия',
        question: stalled.length ? 'Какое следующее действие у каждого проекта?' : 'Здесь всё в порядке.',
        entries: stalled.map((p) => ({
          kind: 'project',
          id: p.id,
          title: p.outcome,
          detail: 'нет следующего действия',
          proposals: [prop('next_action', 'Задать следующее действие', { needs_title: true })],
        })),
      },
      {
        id: 'someday',
        title: 'Когда-нибудь',
        question: someday.length ? 'Что из этого пора начать, а что уже не нужно?' : 'Здесь всё в порядке.',
        entries: someday.map((i) => ({ kind: 'item', id: i.id, title: i.title, proposals: [prop('drop', 'Снять')] })),
      },
      { id: 'calendar', title: 'Календарь на неделю вперёд', question: 'Что на неделе требует подготовки?', note: 'Календарь не подключён.', entries: [] },
      ...(pr.goals !== false
        ? [{ id: 'goals', title: 'Цели', question: 'Как идут цели и что следующее по каждой?', entries: [...goals.values()].map((d) => ({ kind: 'goal', id: d.goal.id, title: d.goal.title, detail: d.progress.percent != null ? `${d.progress.percent}%` : undefined })) }]
        : []),
    ].map((st) => ({ done: false, ...st }))
    return {
      id: id('rv-'),
      status: 'open',
      trigger: 'manual',
      created_at: now(),
      updated_at: now(),
      as_of: now(),
      tone: 'neutral',
      intro: `Еженедельный обзор. Во «Входящих»: ${inboxItems.length}. Проектов без следующего действия: ${stalled.length}.`,
      source: 'template',
      steps,
      outcome: { accepted: 0, skipped: 0, failed: 0, completed: 0, deferred: 0, dropped: 0, next_actions: 0 },
      deliveries: [],
    }
  }

  // ---- document search and index (add-search-ui) ----
  const docs = opts.files ?? []
  // ---- add-skills-registry, add-mcp-client, add-model-routing: the «Расширения» screen ----
  const skills: Record<string, unknown>[] = (opts.skills ?? []).map((s) => ({ files: 1, bytes: 100, has_scripts: false, scope: 'user', path: `/data/skills/${String(s.name)}`, ...s }))
  const mcpServers: (Record<string, unknown> & { toolList?: Record<string, unknown>[] })[] = (opts.mcpServers ?? []).map((s) => ({ scope: 'user', enabled: true, tools: 0, config: {}, ...s }))

  // ---- people (add-people-v0) ----
  type Ent = Record<string, unknown> & {
    id: string
    name: string
    kind: string
    aliases: string[]
    emails: string[]
    private: boolean
    facts: Record<string, unknown>[]
    interactions: Record<string, unknown>[]
    waiting: Record<string, unknown>[]
    upcoming: Record<string, unknown>[]
    merged_into?: string
  }
  const peopleToday = opts.peopleToday ?? '2026-12-03'
  const people: FakeHandle['people'] = new Map()
  const ent = (pid: string) => people.get(pid) as Ent | undefined
  const deletedPeople = new Map<string, Ent[]>()
  for (const x of opts.people ?? []) {
    people.set(x.id, { kind: 'person', aliases: [], emails: [], private: (x.kind ?? 'person') === 'person', facts: [], interactions: [], waiting: [], upcoming: [], ...x })
    // own copies: tests change them, the fixtures are shared between tests
    const own = people.get(x.id) as Ent
    own.facts = [...own.facts]
  }
  const proposals: Record<string, unknown>[] = (opts.peopleProposals ?? []).map((p) => ({ note: '', facts: [], source: { type: 'manual' }, model: 'fake/echo', created_at: '2026-12-03T09:00:00Z', ...p }))
  const dayNum = (d: string) => Date.UTC(Number(d.slice(0, 4)), Number(d.slice(5, 7)) - 1, Number(d.slice(8, 10))) / 86_400_000
  const dayStr = (n: number) => new Date(n * 86_400_000).toISOString().slice(0, 10)
  const roots = () => [...people.values()].map((e) => e as Ent).filter((e) => !e.merged_into)
  const mergedOf = (e: Ent) => [...people.values()].map((x) => x as Ent).filter((x) => x.merged_into === e.id)
  const allNames = (e: Ent) => [e.name, ...e.aliases]
  const summary = (e: Ent) => {
    const past = e.interactions.map((i) => String(i.date)).filter((d) => d <= peopleToday).sort()
    const last = past.at(-1)
    const next = e.upcoming.map((u) => String(u.start)).sort()[0]
    return {
      id: e.id,
      kind: e.kind,
      name: e.name,
      aliases: e.aliases,
      private: e.private,
      ...(last ? { last_contact: last, days_since_contact: dayNum(peopleToday) - dayNum(last) } : {}),
      contact_count: past.length,
      open_waiting: e.waiting.length,
      ...(next ? { next_meeting: next } : {}),
    }
  }
  const personDetail = (e: Ent) => ({
    person: summary(e),
    emails: e.emails,
    merged: mergedOf(e).map((m) => ({ id: m.id, name: m.name, aliases: m.aliases, merged_at: '2026-12-03T10:00:00Z' })),
    facts: e.facts,
    interactions: [...e.interactions].sort((a, b) => String(b.date).localeCompare(String(a.date))),
    waiting: e.waiting,
    upcoming: e.upcoming,
    today: peopleToday,
  })
  /** An id or a name (exact, any case) → one root entity. */
  const resolvePerson = (ref: string): Ent => {
    const byId = ent(ref)
    if (byId) return byId.merged_into ? ent(byId.merged_into)! : byId
    const low = ref.toLowerCase()
    const hits = roots().filter((e) => allNames(e).some((n) => n.toLowerCase() === low))
    if (hits.length > 1) throw err('ambiguous', `«${ref}» matches several people: ${hits.map((h) => h.name).join(', ')}`)
    if (!hits.length) throw err('not_found', `no person «${ref}»`)
    return hits[0]
  }
  /** Candidates by the first 4 letters of the name (stems, as the daemon matches). */
  const stemMatches = (word: string) => {
    const st = word.toLowerCase().slice(0, 4)
    return roots().filter((e) => allNames(e).some((n) => n.toLowerCase().split(/\s+/).some((w) => w.startsWith(st))))
  }
  const whenDate = (when?: unknown, date?: unknown): string => {
    if (typeof date === 'string' && date) {
      if (!/^\d{4}-\d{2}-\d{2}$/.test(date)) throw err('invalid_request', `invalid date \`${date}\``)
      return date
    }
    if (typeof when !== 'string' || !when.trim() || when.trim() === 'сегодня') return peopleToday
    if (when.trim() === 'вчера') return dayStr(dayNum(peopleToday) - 1)
    if (when.trim() === 'позавчера') return dayStr(dayNum(peopleToday) - 2)
    throw err('invalid_request', `cannot understand the date «${when}»`)
  }
  const newEntity = (r: { name: string; kind?: string; aliases?: string[]; emails?: string[]; private?: boolean }) => {
    const e: Ent = {
      id: id('p-'),
      name: r.name,
      kind: r.kind ?? 'person',
      aliases: r.aliases ?? [],
      emails: r.emails ?? [],
      private: r.private ?? (r.kind ?? 'person') === 'person',
      facts: [],
      interactions: [],
      waiting: [],
      upcoming: [],
    }
    people.set(e.id, e)
    return e
  }
  const addInteraction = (ps: Ent[], kind: string, date: string, note: string, source: unknown = { type: 'manual' }) => {
    const v = { id: id('int-'), kind, date, people: ps.map((p) => ({ id: p.id, name: p.name })), note, source, private: true, recorded_at: now() }
    for (const p of ps) p.interactions.push(v)
    return v
  }
  const personFact = (e: Ent, text: string, priv = true, source: unknown = { type: 'manual' }) => {
    const f = { id: id('pf-'), text, kind: 'person', entities: [e.name], scope: 'global', valid_from: peopleToday, valid_to: null, recorded_at: now(), source, confidence: 1, private: priv, pinned: false }
    e.facts.unshift(f)
    return f
  }
  const mcpInfo = (s: Record<string, unknown>) => Object.fromEntries(Object.entries(s).filter(([k]) => k !== 'toolList'))
  let routing: Record<string, unknown> = {
    file: '~/config/policy.yaml',
    configured: false,
    policy: {},
    task_classes: { chat: 'default', code: 'deep', brief: 'fast' },
    key_terms: { chatgpt: 'any', 'kimi-code': 'interactive' },
    spend: { today_usd: 0, month_usd: 0, exceeded: false },
    recent: [],
    ...opts.routing,
  }
  const indexRoots: Record<string, unknown>[] = [...new Set(docs.map((f) => f.path.replace(/\/[^/]*$/, '')))].map((p) => ({
    path: p,
    source: 'settings',
    exists: true,
    files: docs.filter((f) => f.path.startsWith(`${p}/`)).length,
    errors: 0,
  }))
  const indexStatus = () => ({
    enabled: true,
    state: 'idle',
    files: docs.length,
    chunks: docs.reduce((n, f) => n + f.hits.length, 0),
    errors: 0,
    bytes: 48_000,
    watching: true,
    roots: indexRoots,
    recent_errors: [],
    ...opts.index,
  })
  const searchDocs = (a: Record<string, unknown>) => {
    const words = String(a.query ?? '')
      .toLowerCase()
      .split(/[^\p{L}\p{N}]+/u)
      .filter((x) => x.length > 1)
    const stems = words.map((x) => x.slice(0, 4))
    const kinds = (a.kinds as string[] | undefined) ?? []
    const groups = docs
      .filter((f) => !kinds.length || kinds.includes(f.kind))
      .filter((f) => !a.project || (f.projects ?? []).includes(a.project as string))
      .map((f) => {
        const hits = f.hits
          .map((h) => {
            const highlights: [number, number][] = []
            const re = /[\p{L}\p{N}]+/gu
            let m: RegExpExecArray | null
            while ((m = re.exec(h.text))) {
              if (stems.some((st) => m![0].toLowerCase().startsWith(st))) highlights.push([m.index, m.index + m[0].length])
            }
            const name = f.path.replace(/^.*\//, '')
            return { locator: h.locator, label: h.label, cite: `${name}, ${h.label}`, snippet: h.text, highlights, score: highlights.length }
          })
          .filter((h) => h.score > 0)
          .sort((x, y) => y.score - x.score)
        return {
          path: f.path,
          name: f.path.replace(/^.*\//, ''),
          kind: f.kind,
          format: f.format ?? f.path.replace(/^.*\./, ''),
          projects: f.projects ?? [],
          modified: '2026-11-30T12:00:00Z',
          hits,
        }
      })
      .filter((g) => g.hits.length)
      .sort((x, y) => y.hits[0].score - x.hits[0].score)
    return { query: a.query, groups, took_ms: 4, indexing: false }
  }

  const need = () => {
    if (!handle.running) throw err('not_running', 'the daemon is not running')
  }
  const view = () => ({ default_model: settings.default_model, values: settings.values })

  let missing = [...(opts.missing ?? [])]
  // command prefix → feature group (lh_proto::compat)
  const FEATURE_OF: [RegExp, string][] = [
    [/^(workspace|template)/, 'workspaces'],
    [/^search_all$/, 'search_all'],
    [/^(search_|index_)/, 'files'],
    [/^(goal_nudges|set_goal_nudges|reminder)/, 'reminders'],
    [/^goal/, 'goals'],
    [/^review/, 'reviews'],
    [/^composer_/, 'composer'],
    [/^inbox_(suggestions|clarify|accept|reject)$/, 'clarify'],
    [/^inbox_/, 'inbox'],
    [/^(tasks_|task_|projects_list)/, 'tasks'],
    [/^brief_/, 'briefs'],
    [/^calendar_/, 'calendar'],
    [/^telegram_/, 'telegram'],
    [/^backup_/, 'backup'],
    [/^(people_|person_|interaction_)/, 'people'],
    [/^speech_/, 'speech'],
    [/^plan_/, 'plan'],
    [/^flow/, 'flows'],
  ]
  // the plan and the flows (add-gantt, add-reflection-sankey)
  const plans = new Map<string, Record<string, any>>(Object.entries(structuredClone(opts.plans ?? {})) as [string, Record<string, any>][]) // eslint-disable-line @typescript-eslint/no-explicit-any
  const planUndo = new Map<string, { key: string; before: string }>()
  const shiftDay = (d: string, n: number) => new Date(Date.parse(`${d}T00:00:00Z`) + n * 86_400_000).toISOString().slice(0, 10)
  const dayDiff = (a: string, b: string) => Math.round((Date.parse(`${b}T00:00:00Z`) - Date.parse(`${a}T00:00:00Z`)) / 86_400_000)
  const planOf = (key: string) => {
    let p = plans.get(key)
    if (!p) {
      const [scope, pid] = key.split(':')
      p = { scope, id: pid, title: 'План', today: '2026-12-01', from: '2026-12-01', to: '2026-12-14', bars: [], milestones: [], links: [], weeks: [], capacity_h: 30, critical: [], projects: [] }
      plans.set(key, p)
    }
    return p
  }
  const planWith = (pred: (p: Record<string, any>) => boolean) => [...plans.entries()].find(([, p]) => pred(p)) // eslint-disable-line @typescript-eslint/no-explicit-any
  const planChanged = (key: string, before: string, summary: string, task?: unknown) => {
    const undoId = id('u-plan-')
    planUndo.set(undoId, { key, before })
    return { summary, undo_id: undoId, task, warnings: [] }
  }
  const flowsView: Record<string, any> | null = opts.flows ? (structuredClone(opts.flows) as Record<string, any>) : null // eslint-disable-line @typescript-eslint/no-explicit-any

  // the daemon's speaker without sound (add-tts)
  const speech: Rec = { state: 'idle', source: null, paragraph: 0, paragraphs: 0, progress: 0 }
  const spoken: FakeHandle['spoken'] = []
  // natural voices (simplify-voice-ux): a download takes three status reads
  const piper = [
    { id: 'piper:ru_RU-irina-medium', name: 'Ирина', lang: 'ru', gender: 'female' },
    { id: 'piper:ru_RU-denis-medium', name: 'Денис', lang: 'ru', gender: 'male' },
    { id: 'piper:en_US-amy-medium', name: 'Amy', lang: 'en', gender: 'female' },
  ].map((v) => ({
    ...v,
    bytes: 67_000_000,
    state: opts.speech?.piperReady?.includes(v.id) ? 'ready' : 'missing',
    downloaded: 0,
    total: 0,
    error: null as string | null,
  }))
  let piperEngine = Boolean(opts.speech?.piperReady?.length)
  const speechVoices = () => {
    if (opts.speech?.unavailable) return { unavailable: opts.speech.unavailable, voices: [], catalog: [] }
    for (const v of piper.filter((x) => x.state === 'downloading')) {
      v.downloaded = Math.min(v.total, v.downloaded + Math.ceil(v.total / 3))
      if (v.downloaded >= v.total) {
        v.state = 'ready'
        piperEngine = true
      }
    }
    const ready = piper.filter((v) => v.state === 'ready')
    const system = opts.speech?.voices ?? [
      { id: 'Milena', name: 'Milena', lang: 'ru' },
      { id: 'Yuri (Enhanced)', name: 'Yuri (Enhanced)', lang: 'ru' },
      { id: 'Daniel', name: 'Daniel', lang: 'en' },
    ]
    const voices = [
      ...ready.map((v) => ({ id: v.id, name: `${v.name} (Piper)`, lang: v.lang, engine: 'piper' })),
      ...system.map((v) => ({ ...v, engine: 'system' })),
    ]
    const ru = ready.find((v) => v.lang === 'ru')?.id ?? system.find((v) => v.lang === 'ru' && /Enhanced|Premium/.test(v.name))?.id ?? system.find((v) => v.lang === 'ru')?.id
    return {
      engine: 'say',
      voices,
      catalog: piper.map((v) => ({ ...v })),
      engine_bytes: piperEngine ? 0 : 27_000_000,
      default_voice: ru ?? null,
      default_voice_en: ready.find((v) => v.lang === 'en')?.id ?? null,
    }
  }
  const paraMs = opts.speech?.paragraphMs ?? 1500
  let speechTimer: ReturnType<typeof setInterval> | null = null
  const speechStop = () => {
    if (speechTimer) clearInterval(speechTimer)
    speechTimer = null
    speech.state = 'idle'
  }
  /** Paragraphs a voice would read: no code fences, tables or images. */
  const speechParagraphs = (text: string) =>
    text
      .replace(/```[\s\S]*?(```|$)/g, '\n\n')
      .split(/\n\s*\n/)
      .map((p) =>
        p
          .split('\n')
          .filter((l) => !/^\s*\|/.test(l) && !/^\s*!\[/.test(l))
          .join(' '),
      )
      .filter((p) => /[\p{L}\p{N}]/u.test(p)).length

  async function call(cmd: string, a: Record<string, unknown> = {}): Promise<unknown> {
    const feature = FEATURE_OF.find(([re]) => re.test(cmd))?.[1]
    if (handle.running && feature && missing.includes(feature))
      throw err('service_outdated', 'the service is older than the app; update it with `lh service update`')
    switch (cmd) {
      case 'health':
        return handle.running
          ? {
              running: true,
              address: 'http://127.0.0.1:38470',
              version: '0.3.0',
              error: null,
              api: missing.length ? 1 : 2,
              missing,
              outdated: missing.length > 0,
              app_version: '0.3.0',
            }
          : { running: false, address: 'http://127.0.0.1:38470', version: null, error: 'connection refused', app_version: '0.3.0' }
      case 'install_service':
        await sleep(delay)
        handle.running = true
        installed = true
        return call('health')
      case 'update_service': {
        if (!installed) throw err('not_installed', 'service is not installed. Install it with: lh service install')
        const ch = a.onStep as { onmessage: (s: string) => void }
        for (const step of ['copy', 'restart', 'check']) {
          ch.onmessage(step)
          await sleep(delay * 4)
        }
        const changed = missing.length > 0
        missing = []
        handle.missing = missing
        return { changed, from: '0.2.0', status: await call('health') }
      }
      case 'service_info':
        return {
          installed,
          state: handle.running ? 'running' : installed ? 'stopped' : 'not_loaded',
          pid: handle.running ? 4412 : null,
          program: installed ? '/Users/me/Library/Application Support/LittleHelper/bin/lhd' : null,
          pinned: installed,
          app_version: '0.3.0',
          status: await call('health'),
        }
      case 'hide_quick':
      case 'open_in_main':
      case 'choose_model':
        return null
      case 'get_shortcut':
        return shortcut
      case 'set_shortcut': {
        const s = String(a.shortcut ?? '').trim()
        if (!s.includes('+')) shortcut = { ...shortcut, error: `cannot register ${s}: invalid` }
        else shortcut = { shortcut: s, registered: true, error: null }
        return shortcut
      }
    }
    need()
    switch (cmd) {
      case 'list_threads':
        return queryThreads({})
      case 'threads_query':
        return queryThreads((a.query ?? {}) as Record<string, unknown>)
      case 'thread_update': {
        const th = threads.get(a.threadId as string)
        if (!th || th.deleted_at) throw err('not_found', 'no such thread')
        const c = (a.change ?? {}) as { title?: string; pinned?: boolean; archived?: boolean; workspaceId?: string }
        if (c.title !== undefined) {
          if (!c.title.trim()) throw err('invalid_request', 'empty title')
          th.title = c.title.trim()
        }
        if (c.archived === true) Object.assign(th, { archived_at: th.archived_at ?? now(), pinned: false })
        if (c.archived === false) th.archived_at = null
        if (c.pinned !== undefined) th.pinned = c.pinned
        if (c.workspaceId !== undefined) {
          const d = c.workspaceId ? wsOf(c.workspaceId) : null
          th.workspace_id = (d?.workspace.id as string) ?? null
          th.workspace = (d?.workspace.name as string) ?? null
        }
        threadsChanged()
        return { ...th }
      }
      case 'thread_delete': {
        const th = threads.get(a.threadId as string)
        if (!th || th.deleted_at) throw err('not_found', 'no such thread')
        th.deleted_at = now()
        threadsChanged()
        return { id: th.id, deleted_at: th.deleted_at, purge_at: th.deleted_at }
      }
      case 'thread_restore': {
        const th = threads.get(a.threadId as string)
        if (!th) throw err('not_found', 'no such thread')
        th.deleted_at = null
        threadsChanged()
        return { ...th }
      }
      case 'get_events': {
        const list = events.get(a.threadId as string)
        if (!list) throw err('not_found', 'no such thread')
        return list.filter((e) => (e.seq as number) > (a.after as number))
      }
      case 'create_thread':
        if (!String(a.text ?? '').trim()) throw err('invalid_request', 'empty message')
        return { ...createThread(String(a.text).split('\n')[0].slice(0, 60)) }
      case 'speech_status':
        return { ...speech }
      case 'speech_voices':
        return speechVoices()
      case 'speech_voice_download': {
        const v = piper.find((x) => x.id === a.voice || x.id === `piper:${String(a.voice)}`)
        if (!v) throw err('invalid_request', `unknown voice \`${String(a.voice)}\``)
        if (v.state !== 'ready') {
          v.state = 'downloading'
          v.downloaded = 0
          v.total = v.bytes + (piperEngine ? 0 : 27_000_000)
        }
        return speechVoices()
      }
      case 'speech_speak': {
        if (opts.speech?.unavailable) throw err('no_voice', opts.speech.unavailable)
        const text = String(a.text ?? '')
        const n = speechParagraphs(text)
        if (!n) throw err('nothing_to_say', 'нечего озвучить: в тексте только код, таблицы или ссылки')
        speechStop()
        spoken.push({ text, source: (a.source as string) ?? null, voice: (a.voice as string) ?? null, rate: (a.rate as number) ?? null })
        Object.assign(speech, { state: 'playing', source: a.source ?? null, paragraph: 0, paragraphs: n, progress: 0, error: null })
        let played = 0
        speechTimer = setInterval(() => {
          if (speech.state !== 'playing') return
          played += 100
          speech.progress = Math.min(1, played / (n * paraMs))
          speech.paragraph = Math.min(n - 1, Math.floor(played / paraMs))
          if (speech.progress >= 1) speechStop()
        }, 100)
        return { ...speech }
      }
      case 'speech_control': {
        if (a.action === 'pause' && speech.state === 'playing') speech.state = 'paused'
        else if (a.action === 'resume' && speech.state === 'paused') speech.state = 'playing'
        else if (a.action === 'stop') speechStop()
        return { ...speech }
      }
      case 'send_message': {
        speechStop()
        const text = String(a.text ?? '').trim()
        if (!text) throw err('invalid_request', 'empty message')
        const th = a.threadId ? threads.get(a.threadId as string) : createThread(text.slice(0, 60))
        if (!th) throw err('not_found', 'no such thread')
        if (!a.model && !settings.default_model) throw err('no_model', 'no default model')
        const refs = (a.contextRefs as { kind: string; id: string }[] | undefined) ?? []
        for (const r of refs) {
          const f = r.kind === 'fact' ? facts.get(r.id) : undefined
          if (r.kind === 'fact' && !f) throw err('invalid_request', `context \`${r.kind}:${r.id}\` not found`)
          const model = (a.model as string) || (th as { model?: string | null }).model || settings.default_model || ''
          if (f?.private && !/^(local|ollama)\//.test(model)) throw err('forbidden', `fact \`${r.id}\` is private`)
        }
        const e = push(th.id, {
          type: 'user_message',
          text,
          ...(a.toolHint ? { tool_hint: a.toolHint } : {}),
          ...(refs.length ? { context_refs: refs } : {}),
        })
        void runTurn(th.id, text, (a.model as string) || (th as { model?: string | null }).model || null)
        return { thread: { ...th }, seq: e.seq }
      }
      case 'stop': {
        let stopped = false
        for (const t of turns.values()) {
          if (t.thread === a.threadId && !t.stop) {
            t.stop = true
            stopped = true
          }
        }
        for (const [callId, r] of waiting) {
          waiting.delete(callId)
          r('deny')
        }
        return stopped
      }
      case 'resolve_approval': {
        const r = waiting.get(a.callId as string)
        // a seeded journal: the card is answered in the journal only
        const seeded = !r && (events.get(a.threadId as string) ?? []).find((e) => e.type === 'approval_requested' && e.call_id === a.callId)
        if (seeded) {
          push(a.threadId as string, { type: 'approval_resolved', turn_id: seeded.turn_id, call_id: a.callId, tool: seeded.tool, decision: a.decision })
          return a.decision
        }
        if (!r) throw err('not_found', 'no pending approval')
        waiting.delete(a.callId as string)
        r(a.decision as string)
        return a.decision
      }
      case 'list_models':
        return {
          providers: [
            { id: 'fake', protocol: 'fake', models: ['echo', 'smart'], key: 'not_needed' },
            { id: 'openai', protocol: 'openai-responses', models: ['gpt-5'], key: secrets.has('openai') ? 'ok' : 'missing' },
            ...(secrets.has('openrouter') ? [{ id: 'openrouter', protocol: 'chat-completions', models: ['anthropic/claude-opus-5-5'], key: 'ok' }] : []),
            ...(chatgpt.signedIn ? [{ id: 'chatgpt', protocol: 'openai-responses', models: ['gpt-6-luna'], key: 'ok' }] : []),
          ],
        }
      case 'chatgpt_status':
      case 'chatgpt_login': {
        if (cmd === 'chatgpt_login' && chatgpt.login !== 'waiting') {
          chatgpt.login = 'waiting'
          chatgpt.error = null
          void sleep(delay * 20).then(() => {
            if (opts.chatgpt?.fail) {
              chatgpt.login = 'failed'
              chatgpt.error = opts.chatgpt.fail
            } else {
              chatgpt.login = 'done'
              chatgpt.signedIn = true
            }
          })
        }
        const email = opts.chatgpt?.email ?? 'marina@example.com'
        return {
          signed_in: chatgpt.signedIn,
          accounts: chatgpt.signedIn ? [{ label: email, email, plan_usage: true, signed_in: true, active: true }] : [],
          login: chatgpt.login,
          ...(chatgpt.login === 'waiting' ? { url: 'https://auth.openai.com/oauth/authorize?client_id=dynamic_agent_client' } : {}),
          ...(chatgpt.error ? { error: chatgpt.error } : {}),
        }
      }
      case 'secrets_presence':
        return { store: 'memory', secrets: ((a.accounts as string[]) ?? []).map((x) => ({ account: x, present: secrets.has(x) })) }
      case 'secret_set': {
        const acc = String(a.account ?? '')
        if (!acc || acc.includes(':') || /[\s/]/.test(acc)) throw err('invalid_account', `the app cannot write the secret \`${acc}\``)
        if (!String(a.value ?? '').trim()) throw err('invalid_request', 'empty value, nothing stored')
        secrets.add(acc)
        if (acc === 'telegram') Object.assign(tg, { token_set: true, bot: { id: 1, username: 'little_helper_bot' }, polling: true })
        return { account: acc, changed: true, store: 'memory' }
      }
      case 'secret_delete': {
        const acc = String(a.account ?? '')
        if (acc.includes(':')) throw err('invalid_account', `the app cannot write the secret \`${acc}\``)
        const changed = secrets.delete(acc)
        return { account: acc, changed, store: 'memory' }
      }
      case 'calendar_connect_eventkit':
        await sleep(delay)
        opts.calendar = { events: [] }
        return { account: { id: 'cal-1', kind: 'eventkit', name: 'Календарь macOS' }, calendars: [] }
      case 'get_settings':
        return view()
      case 'set_default_model':
        settings.default_model = String(a.model)
        return view()
      case 'follow': {
        const list = events.get(a.threadId as string)
        if (!list) throw err('not_found', 'no such thread')
        const ch = a.onEvent as { onmessage: (i: unknown) => void }
        follower = { threadId: a.threadId as string, ch }
        const replay = list.filter((e) => (e.seq as number) > (a.after as number))
        setTimeout(() => replay.forEach((e) => ch.onmessage({ event: e })), 0)
        return null
      }
      case 'unfollow':
        follower = null
        return null
      case 'memory_list':
        return [...facts.values()].filter((f) => !f.valid_to).reverse()
      case 'memory_get': {
        const f = facts.get(a.id as string)
        if (!f) throw err('not_found', 'no such fact')
        return { fact: f, history: history(f.id as string) }
      }
      case 'memory_update': {
        const u = a.update as Record<string, unknown>
        let f = facts.get(a.id as string)
        if (!f) throw err('not_found', 'no such fact')
        if (u.text !== undefined || u.kind !== undefined)
          f = supersede(f, (u.text as string) ?? (f.text as string), { kind: u.kind ?? f.kind })
        if (u.pinned !== undefined) f.pinned = u.pinned
        if (u.private !== undefined) f.private = u.private
        return f
      }
      case 'memory_forget': {
        // a fact on a person page is no longer current there either
        for (const e of [...people.values()].map((x) => x as Ent)) {
          const i = e.facts.findIndex((x) => x.id === a.id)
          if (i >= 0) return { ...e.facts.splice(i, 1)[0], valid_to: now() }
        }
        const f = facts.get(a.id as string)
        if (!f) throw err('not_found', 'no such fact')
        f.valid_to = now()
        return f
      }
      case 'memory_erase':
        for (const v of history(a.id as string)) facts.delete(v.id as string)
        return { erased: a.id }
      case 'memory_candidates':
        return [...candidates.values()]
      case 'memory_accept': {
        const c = candidates.get(a.id as string)
        if (!c) throw err('not_found', 'no such candidate')
        candidates.delete(a.id as string)
        const text = (a.text as string) ?? (c.text as string)
        const old = c.replaces ? facts.get(c.replaces as string) : null
        return old && !old.valid_to
          ? supersede(old, text, { source: c.source })
          : fact(text, { source: c.source, kind: c.kind })
      }
      case 'memory_reject':
        candidates.delete(a.id as string)
        return { rejected: a.id }
      case 'list_modules':
        return modules()
      case 'set_module': {
        const p = (settings.values.modules as Record<string, Record<string, boolean>>)[a.id as string]
        const key = (a.part as string | null) ?? 'enabled'
        if (!p || !(key in p)) throw err('invalid_request', `unknown key modules.${a.id}.${key}`)
        p[key] = a.enabled as boolean
        return view()
      }
      case 'set_ui_mode':
        if (a.mode !== 'simple' && a.mode !== 'extended') throw err('invalid_request', `unknown mode ${a.mode}`)
        settings.values.ui = { mode: a.mode }
        return view()
      case 'usage': {
        // the report of the last `days` days (per_day is filtered and summed like the daemon does)
        const u = opts.usage as { per_day?: { cost_usd: number | null; turns: number; input_tokens: number; output_tokens: number }[] } | undefined
        if (u?.per_day && (a.days as number) < u.per_day.length) {
          const per_day = u.per_day.slice(-(a.days as number))
          const sum = (k: 'turns' | 'input_tokens' | 'output_tokens') => per_day.reduce((n, d) => n + d[k], 0)
          const cost = per_day.some((d) => d.cost_usd !== null) ? per_day.reduce((n, d) => n + (d.cost_usd ?? 0), 0) : null
          return { ...u, days: a.days, per_day, total: { turns: sum('turns'), input_tokens: sum('input_tokens'), output_tokens: sum('output_tokens'), cost_usd: cost } }
        }
        return (
          opts.usage ?? {
            days: a.days,
            from: '2026-10-03',
            to: '2026-11-01',
            models: [],
            per_day: [],
            total: { turns: 0, input_tokens: 0, output_tokens: 0, cost_usd: null },
            unpriced: [],
          }
        )
      }
      case 'activity':
        return { turns: activity().slice(0, a.limit as number) }
      case 'permissions': {
        const grants = [...threads.values()].flatMap((th) =>
          grantsOf(th.id).map((g) => ({ thread_id: th.id, thread_title: th.title, tool: g.tool, granted_at: g.ts, seq: g.seq })),
        )
        return { tools: TOOLS, grants }
      }
      case 'revoke_grant': {
        const tid = a.threadId as string
        if (!grantsOf(tid).some((g) => g.tool === a.tool)) throw err('not_found', `${a.tool} is not allowed for the thread`)
        const e = push(tid, { type: 'grant_revoked', tool: a.tool })
        return { thread_id: tid, tool: a.tool, seq: e.seq }
      }
      case 'mcp_log':
        return (opts.mcpLog ?? []).slice(0, a.limit as number)
      case 'memory_search': {
        const words = String(a.q ?? '')
          .toLowerCase()
          .split(/\s+/)
          .filter(Boolean)
          .map((w) => w.slice(0, 5))
        return [...facts.values()]
          .filter((f) => a.history || !f.valid_to)
          .map((f) => {
            const text = String(f.text).toLowerCase()
            const hits = words.filter((w) => text.includes(w)).length
            return { ...f, current: !f.valid_to, score: hits ? hits / 60 : 0 }
          })
          .filter((f) => f.score > 0)
          .sort((x, y) => y.score - x.score)
          .slice(0, a.limit as number)
      }
      case 'memory_reindex':
        return { facts: facts.size }
      case 'inbox_list':
        return [...inbox.values()].filter((i) => a.status === 'all' || i.status === a.status)
      case 'inbox_suggestions':
        return [...suggestions.entries()]
          .filter(([k]) => inbox.get(k)?.status === 'inbox')
          .map(([k, s]) => ({ item: inbox.get(k), suggestion: s }))
      case 'inbox_clarify': {
        const item = inbox.get(a.id as string)
        if (!item) throw err('not_found', 'no such item')
        await sleep(delay)
        const s = { inbox_id: item.id, kind: 'action', next_action: item.text, model: 'fake/echo', created_at: now(), reason: 'Одно действие' }
        suggestions.set(item.id as string, s)
        return { item, suggestion: s }
      }
      case 'inbox_accept': {
        // the daemon's rules (add-clarify-split): every part becomes an item in one step;
        // `request.edit` edits part 1, `request.parts[{part: N, edit}]` part N
        const item = inbox.get(a.id as string)
        const s = suggestions.get(a.id as string)
        if (!item || !s) throw err('not_found', 'no suggestion')
        const req = (a.request ?? {}) as { edit?: Record<string, unknown>; parts?: { part: number; edit?: Record<string, unknown> }[] }
        const parts = ((s.parts as Record<string, unknown>[] | undefined)?.length ? s.parts : [s]) as Record<string, unknown>[]
        for (const pe of req.parts ?? [])
          if (pe.part < 1 || pe.part > parts.length) throw err('invalid_request', `no part ${pe.part}`)
        const made = parts
          .map((p0, i) => {
            const edit = { ...(i === 0 ? req.edit : {}), ...req.parts?.find((x) => x.part === i + 1)?.edit }
            const p = { ...p0, ...edit } as Record<string, unknown>
            if (p.kind === 'trash') return null
            const due = typeof edit.due === 'string' ? { text: edit.due, display: edit.due } : p.due
            const task = {
              id: id('task'),
              title: (p.next_action as string) ?? item.text,
              status: p.kind === 'waiting' ? 'waiting' : p.kind === 'someday' ? 'someday' : 'next',
              contexts: p.context ? [p.context] : [],
              ...(due ? { due } : {}),
              inbox_id: item.id,
              created_at: now(),
              updated_at: now(),
            }
            tasks.set(task.id, task)
            return task
          })
          .filter((x) => x !== null)
        item.status = 'processed'
        suggestions.delete(a.id as string)
        return { inbox: item, item: made[0], ...(made.length > 1 ? { items: made } : {}) }
      }
      case 'inbox_reject': {
        const s = suggestions.get(a.id as string)
        if (!s) throw err('not_found', 'no suggestion')
        const parts = s.parts as Record<string, unknown>[] | undefined
        const n = a.part as number | undefined
        if (n === undefined || n === null || !parts?.length) {
          suggestions.delete(a.id as string)
          return { id: a.id }
        }
        if (n < 1 || n > parts.length) throw err('invalid_request', `no part ${n}`)
        const rest = parts.filter((_, i) => i !== n - 1)
        // the flat fields are part 1; a single part left is a plain card again
        const { parts: _drop, ...flat } = s
        void _drop
        suggestions.set(a.id as string, { ...flat, ...rest[0], ...(rest.length > 1 ? { parts: rest } : {}) })
        return { id: a.id, part: n }
      }
      case 'task_complete': {
        const x = tasks.get(a.id as string)
        if (!x) throw err('not_found', 'no such task')
        x.status = 'done'
        return { item: x, project_stalled: false }
      }
      case 'tasks_list':
        if (!['all', 'next', 'waiting', 'someday', 'reference', 'done', 'trashed'].includes(a.status as string))
          throw err('invalid_request', `unknown status ${a.status}`)
        return [...tasks.values()].filter((x) => a.status === 'all' || x.status === a.status)
      case 'tasks_now': {
        // a simplified daemon ranking: overdue, due today, dated, undated; then by age
        const d0 = new Date()
        const p2 = (k: number) => String(k).padStart(2, '0')
        const today = `${d0.getFullYear()}-${p2(d0.getMonth() + 1)}-${p2(d0.getDate())}`
        const day = (x: Record<string, unknown>) => ((x.due as { value?: string } | undefined)?.value ?? '').slice(0, 10)
        const rank = (x: Record<string, unknown>) => (!day(x) ? 3 : day(x) < today ? 0 : day(x) === today ? 1 : 2)
        const why = (x: Record<string, unknown>) =>
          !day(x) ? [] : day(x) < today ? [`overdue since ${day(x)}`] : day(x) === today ? ['due today'] : [`due ${day(x)}`]
        const want = (a.contexts as string[] | undefined) ?? []
        const open = [...tasks.values()]
          .filter((x) => x.status === 'next')
          .filter((x) => !want.length || ((x.contexts as string[]) ?? []).some((c) => want.includes(c)))
          .sort((a, b) => rank(a) - rank(b) || day(a).localeCompare(day(b)) || String(a.created_at).localeCompare(String(b.created_at)))
        const limit = (a.limit as number | null) ?? 5
        return {
          now: new Date().toISOString(),
          filters: { limit },
          actions: open.slice(0, limit).map((item) => ({ item, reasons: why(item) })),
          total: open.length,
          stalled_projects: (opts.stalledProjects ?? []).map((p) => ({
            ...p,
            status: 'active',
            created_at: '2026-11-01T09:00:00Z',
            updated_at: '2026-11-01T09:00:00Z',
          })),
        }
      }
      case 'composer_commands': {
        const prod = Boolean((settings.values.modules as { productivity: { enabled: boolean } }).productivity.enabled)
        const all = [
          { name: 'capture', args: '<текст>', description: 'Записать во Входящие' },
          { name: 'brief', description: 'Сводка на сегодня', module: 'productivity' },
          { name: 'now', args: '[@контекст]', description: 'Что делать сейчас', module: 'productivity' },
          { name: 'remember', args: '<факт>', description: 'Предложить факт для памяти (на проверку)' },
          { name: 'model', args: '<provider/model>', description: 'Сменить модель этого разговора' },
          { name: 'project', args: '<название | ->', description: 'Привязать разговор к проекту (- отвязать)', module: 'productivity' },
          { name: 'say', args: '[текст]', description: 'Озвучить текст или последний ответ' },
        ]
        const tools = [
          { name: 'fs_read', description: 'Read a text file under the allowed folders.', risk: 'read' },
          { name: 'memory_search', description: 'Search remembered facts.', risk: 'read' },
          { name: 'note_write', description: 'Write a note (asks first).', risk: 'write' },
          { name: 'task_add', description: 'Add one task directly to a list.', risk: 'write', module: 'productivity' },
          { name: 'tasks_now', description: 'Answer what should I do now.', risk: 'read', module: 'productivity' },
        ]
        return { commands: all.filter((c) => prod || !c.module), tools: tools.filter((x) => prod || !x.module) }
      }
      case 'composer_context': {
        const prod = Boolean((settings.values.modules as { productivity: { enabled: boolean } }).productivity.enabled)
        const q = String(a.q ?? '').toLowerCase()
        const hit = (s: unknown) => !q || String(s).toLowerCase().includes(q)
        const model = (a.model as string) || settings.default_model || ''
        const local = /^(local|ollama)\//.test(model)
        const groups: { id: string; title: string; items: Record<string, unknown>[] }[] = []
        if (prod) {
          groups.push({
            id: 'tasks',
            title: 'Задачи',
            items: [...tasks.values()]
              .filter((x) => x.status === 'next' && hit(x.title))
              .slice(0, 8)
              .map((x) => ({ kind: 'task', id: x.id, title: x.title, subtitle: ((x.contexts as string[]) ?? []).join(', ') || undefined })),
          })
          groups.push({
            id: 'projects',
            title: 'Проекты',
            items: (opts.projects ?? []).filter((p) => hit(p.outcome)).map((p) => ({ kind: 'project', id: p.id, title: p.outcome })),
          })
          const ctxs = [...new Set([...tasks.values()].flatMap((x) => (x.contexts as string[]) ?? []))]
          const cq = q.replace(/^@/, '')
          groups.push({
            id: 'contexts',
            title: 'Контексты',
            items: ctxs
              .filter((c) => !cq || c.toLowerCase().replace(/^@/, '').includes(cq))
              .map((c) => ({ kind: 'gtd_context', id: c, title: c, subtitle: 'фильтр для /now' })),
          })
        }
        groups.push({
          id: 'facts',
          title: 'Память',
          items: [...facts.values()]
            .filter((f) => !f.valid_to && hit(f.text))
            .slice(0, 8)
            .map((f) => ({
              kind: 'fact',
              id: f.id,
              title: f.text,
              subtitle: f.kind,
              ...(f.private ? { private: true } : {}),
              ...(f.private && !local ? { disabled: true, reason: 'Личный факт: отправляется только локальной модели' } : {}),
            })),
        })
        groups.push({
          id: 'people',
          title: 'Люди',
          items: roots()
            .filter((e) => e.kind === 'person' && [...allNames(e), ...e.emails].some(hit))
            .slice(0, 8)
            .map((e) => ({
              kind: 'person',
              id: e.id,
              title: e.name,
              ...(e.aliases.length ? { subtitle: e.aliases.join(', ') } : {}),
              ...(e.private ? { private: true } : {}),
              ...(e.private && !local ? { disabled: true, reason: 'Личный человек: отправляется только локальной модели' } : {}),
            })),
        })
        groups.push({
          id: 'threads',
          title: 'Разговоры',
          items: [...threads.values()]
            .filter((t) => t.id !== a.threadId && hit(t.title))
            .slice(0, 8)
            .map((t) => ({ kind: 'thread', id: t.id, title: t.title })),
        })
        return { groups: groups.filter((g) => g.items.length) }
      }
      case 'set_thread_project': {
        const th = threads.get(a.threadId as string)
        if (!th) throw err('not_found', 'no such thread')
        const p = a.projectId ? (opts.projects ?? []).find((x) => x.id === a.projectId) : null
        if (a.projectId && !p) throw err('invalid_request', `project ${a.projectId} not found`)
        th.project_id = p?.id ?? null
        th.project = p?.outcome ?? null
        return { ...th }
      }
      case 'set_thread_model': {
        const th = threads.get(a.threadId as string)
        if (!th) throw err('not_found', 'no such thread')
        th.model = (a.model as string) || null
        return { ...th }
      }
      case 'projects_list':
        return (opts.projects ?? []).map((p) => ({ ...p, status: 'active', created_at: '2026-11-01T09:00:00Z', updated_at: '2026-11-01T09:00:00Z' }))
      case 'inbox_delete':
        if (!inbox.delete(a.id as string)) throw err('not_found', 'no such item')
        return { id: a.id }
      case 'undo_action': {
        const pu = planUndo.get(String(a.id))
        if (pu) {
          planUndo.delete(String(a.id))
          plans.set(pu.key, JSON.parse(pu.before))
          return { id: a.id, thread_id: '', turn_id: '', call_id: '', tool: 'plan_move', summary: '', created_at: now(), expires_at: now(), undone_at: now() }
        }
        for (const [tid, list] of events) {
          const done = list.find((e) => e.type === 'action_done' && e.undo_id === a.id)
          if (!done) continue
          if (list.some((e) => e.type === 'action_undone' && e.undo_id === a.id)) throw err('already_undone', 'already undone')
          push(tid, { type: 'action_undone', undo_id: a.id, call_id: done.call_id, summary: done.summary })
          return { id: a.id, thread_id: tid, turn_id: done.turn_id, call_id: done.call_id, tool: done.tool, summary: done.summary, created_at: now(), expires_at: now(), undone_at: now() }
        }
        throw err('not_found', 'no such action')
      }
      case 'undo_list':
        return { entries: [] }
      case 'project_grants':
        return { grants: (opts.projectGrants ?? []).filter((g) => g.workspace_id === a.workspaceId) }
      case 'revoke_project_grant':
        opts.projectGrants = (opts.projectGrants ?? []).filter((g) => !(g.workspace_id === a.workspaceId && g.tool === a.tool))
        return null
      case 'people_meetings': {
        const evs = opts.calendar?.events ?? []
        return {
          date: '2026-12-03',
          meetings: evs.flatMap((e, i) => {
            const ps = (e.people ?? []).map((pid) => ent(pid)).filter((x): x is Ent => !!x)
            return ps.length ? [{ calendar_id: 'cal-1', uid: `ev-${i}`, instance: e.start, title: e.title, start: e.start, people: ps.map((x) => ({ id: x.id, name: x.name })) }] : []
          }),
        }
      }
      case 'person_prepare': {
        const d = personDetail(resolvePerson(String(a.id)))
        return {
          person: d.person,
          meeting: d.upcoming[0],
          facts: d.facts.slice(0, 10),
          waiting: d.waiting,
          recent: d.interactions.slice(0, 3),
          ...(d.person.private ? { note: 'человек личный: сводку пишет только локальная модель — показано то, что известно' } : { summary: `${d.person.name}: сводка от модели.`, topics: ['сроки'], model: 'fake/echo' }),
          topics: d.person.private ? [] : ['сроки'],
        }
      }
      case 'inbox_capture': {
        const text = String(a.text ?? '').trim()
        if (!text) throw err('invalid_request', 'empty text')
        const it = { id: id('in'), text, status: 'inbox', source: { channel: 'app' }, created_at: now(), updated_at: now(), attachments: [] }
        inbox.set(it.id, it)
        return it
      }
      case 'memory_propose': {
        const c = { id: id('c'), text: String(a.text), kind: 'fact', entities: [], private: false, source: { type: 'thread', thread_id: a.threadId, seq: 0 }, created_at: now() }
        candidates.set(c.id, c)
        return c
      }
      case 'goals_list': {
        const st = (a.status as string) ?? 'active'
        const list = [...goals.values()].filter((d) => st === 'all' || d.goal.status === st)
        return {
          goals: list.map((d) => ({
            goal: d.goal,
            framework_title: d.framework_title,
            progress: d.progress,
            key_results: d.key_results,
            next_action: d.next_action,
          })),
        }
      }
      case 'goal_get':
        return goalOf(a.id)
      case 'goal_create': {
        goalsGate()
        const ng = a.goal as Rec
        const names: Record<string, string> = {
          project_planning: 'Планирование проекта',
          smart: 'SMART',
          okr: 'OKR',
          woop: 'WOOP®',
          twelve_week: '12-недельный год',
        }
        const d = goalDetail({
          title: ng.title,
          goal: { title: ng.title, framework: ng.framework ?? 'project_planning' },
          framework_title: names[(ng.framework as string) ?? 'project_planning'],
          key_results: ((ng.key_results as Rec[]) ?? []).map((k) => ({ start: 0, current: 0, ...k })),
        })
        goals.set(d.goal.id, d)
        return d
      }
      case 'goal_checkin': {
        goalsGate()
        const d = goalOf(a.id)
        const c = a.checkin as Rec
        const krs = d.key_results as Rec[]
        const k = krs.find((x) => x.id === c.kr || x.title === c.kr) ?? (krs.length === 1 ? krs[0] : undefined)
        if (!k) throw err('invalid_request', 'name the key result')
        if (k.kind === 'metric') {
          if (typeof c.value !== 'number') throw err('invalid_request', 'a value is needed')
          k.current = c.value
          k.history = [...(k.history as number[]), c.value].slice(-5)
        } else k.done = c.done ?? true
        const ci = { id: id('ci-'), kr_id: k.id, value: c.value, done: c.done, date: '2026-12-02', created_at: now() }
        d.checkins = [ci, ...(d.checkins as Rec[])]
        recompute(d)
        return { checkin: ci, detail: d }
      }
      case 'goal_analyze': {
        goalsGate()
        const d = goalOf(a.id)
        await sleep(delay)
        const an = {
          id: id('an-'),
          goal_id: d.goal.id,
          status: 'pending',
          model: 'fake/echo',
          created_at: now(),
          warnings: [],
          proposal: {
            alternatives: [],
            key_results: [],
            obstacles: [],
            if_then: [],
            checks: [],
            questions: [],
            ...(opts.proposal ?? {}),
          },
        }
        d.analyses = [an, ...(d.analyses as Rec[])]
        return an
      }
      case 'goal_accept':
      case 'goal_reject': {
        goalsGate()
        const d = goalOf(a.id)
        const an = (d.analyses as Rec[]).find((x) => (a.analysis ? x.id === a.analysis : x.status === 'pending'))
        if (!an || an.status !== 'pending') throw err('conflict', 'no pending analysis')
        an.status = cmd === 'goal_accept' ? 'accepted' : 'rejected'
        if (cmd === 'goal_accept') {
          const pr = an.proposal as Rec
          if ((a.accept as Rec | null)?.use_refined_title && pr.refined_title) d.goal.title = pr.refined_title
          d.goal.if_then = [...(d.goal.if_then as Rec[]), ...((pr.if_then as Rec[]) ?? [])]
          const base = (d.key_results as Rec[]).length
          for (const [i, k] of ((pr.key_results as Rec[]) ?? []).entries())
            (d.key_results as Rec[]).push({
              id: `kr-${d.goal.id}-${base + i}`,
              goal_id: d.goal.id,
              done: false,
              history: [],
              position: base + i,
              ...k,
              current: k.start ?? 0,
            })
          const na = pr.next_action as Rec | undefined
          if (na) {
            const tid = id('t')
            const item = {
              id: tid,
              title: na.title,
              status: 'next',
              contexts: na.context ? [na.context] : [],
              estimate_min: na.estimate_min,
              due: na.due,
              created_at: now(),
              updated_at: now(),
            }
            tasks.set(tid, item)
            d.next_action = item
          }
          recompute(d)
        }
        return d
      }
      case 'goal_reflect': {
        goalsGate()
        const d = goalOf(a.id)
        const r = a.reflection as Rec
        const answers = r.answers as Rec[]
        const ref = {
          id: id('rf-'),
          date: '2026-12-04',
          kind: d.progress.reflection_due ? 'scheduled' : 'on_demand',
          answers,
          summary: answers.length ? `Итог: ${answers[0].answer}` : undefined,
          created_at: now(),
        }
        d.reflections = [ref, ...(d.reflections as Rec[])]
        d.progress.reflection_due = false
        d.progress.next_reflection = '2026-12-11'
        return { reflection: ref, detail: d }
      }
      case 'calendar_today':
      case 'calendar_sync': {
        const c = opts.calendar
        if (!c) return { connected: false, events: null }
        if (c.error) throw err(c.error, `fake calendar read failed: ${c.error}`)
        const d0 = new Date()
        const p2 = (k: number) => String(k).padStart(2, '0')
        const today = `${d0.getFullYear()}-${p2(d0.getMonth() + 1)}-${p2(d0.getDate())}`
        return {
          connected: true,
          events: {
            zone: 'Europe/Moscow',
            from: today,
            to: today,
            stale: c.stale ?? false,
            ...(c.issues ? { issues: c.issues } : {}),
            events: (c.events ?? []).map((e, i) => ({
              calendar_id: 'cal-1',
              account_id: 'acc-1',
              calendar: 'Личный',
              uid: `ev-${i}`,
              instance: e.start,
              all_day: false,
              status: 'confirmed',
              busy: true,
              recurring: false,
              ...e,
            })),
          },
        }
      }
      // ---- weekly review (add-tasks-weekly-review 4.1) ----
      case 'review_current':
        return handle.review && handle.review.status === 'open' ? handle.review : null
      case 'review_start': {
        const pr = (settings.values.modules as Rec).productivity as Rec
        if (!pr.enabled || pr.weekly_review === false) throw err('module_disabled', 'the weekly review is off')
        if (handle.review && handle.review.status === 'open' && !a.fresh) return handle.review
        handle.review = buildReview()
        return handle.review
      }
      case 'review_get':
      case 'review_step_done':
      case 'review_accept':
      case 'review_skip':
      case 'review_complete': {
        const r = handle.review as Rec | null
        if (!r || r.id !== a.id) throw err('not_found', `no review ${String(a.id)}`)
        if (cmd === 'review_get') return r
        if (r.status !== 'open') throw err('conflict', 'the review is closed')
        if (cmd === 'review_step_done') {
          const st = (r.steps as Rec[]).find((x) => x.id === a.step)
          if (!st) throw err('invalid_request', `unknown step ${String(a.step)}`)
          st.done = true
          return r
        }
        if (cmd === 'review_complete') {
          r.status = 'done'
          r.completed_at = now()
          return r
        }
        for (const st of r.steps as Rec[])
          for (const e of st.entries as Rec[])
            for (const p of (e.proposals ?? []) as Rec[]) {
              if (p.id !== a.proposal) continue
              if (p.status !== 'pending') throw err('conflict', 'already decided')
              const o = r.outcome as Rec
              if (cmd === 'review_skip') {
                p.status = 'skipped'
                o.skipped++
                return r
              }
              if (p.needs_title && !String(a.title ?? '').trim()) throw err('invalid_request', 'a title is needed')
              const item = tasks.get(e.id as string)
              if (p.kind === 'complete') {
                if (item) item.status = 'done'
                o.completed++
              } else if (p.kind === 'defer') {
                const date = (a.date as string) || (p.date as string)
                if (item) item.due = { text: date, value: date, display: date }
                p.date = date
                o.deferred++
              } else if (p.kind === 'drop') {
                if (item) item.status = 'dropped'
                o.dropped++
              } else if (p.kind === 'next_action') {
                const tid = id('t-')
                tasks.set(tid, { id: tid, title: String(a.title).trim(), status: 'next', contexts: [], project_id: e.id, created_at: now(), updated_at: now() })
                p.result = tid
                o.next_actions++
              }
              p.status = 'accepted'
              o.accepted++
              // the others of the entry are alternatives: skipped
              for (const q of (e.proposals ?? []) as Rec[]) if (q !== p && q.status === 'pending') q.status = 'skipped'
              return r
            }
        throw err('not_found', `no proposal ${String(a.proposal)}`)
      }
      case 'reviews_list':
        return { reviews: handle.review ? [handle.review] : [] }
      // ---- reminders (add-reminders 5.x) ----
      case 'reminders_list': {
        const want = String(a.status ?? '')
          .split(',')
          .filter(Boolean)
        return [...reminders.values()]
          .filter((r) => !want.length || want.includes(r.status as string))
          .slice(0, (a.limit as number) ?? 50)
      }
      case 'reminder_add': {
        const text = String(a.text ?? '').trim()
        const when = String(a.when ?? '').trim()
        if (!text) throw err('invalid_request', 'empty text')
        if (!when) throw err('invalid_request', 'no time in the text: say when, e.g. «завтра в 10»')
        const m = when.match(/(\d{1,2})(?::(\d{2}))?/)
        const d0 = new Date(Date.now() + (/завтра/.test(when) ? 86_400_000 : 0))
        const p2 = (k: number) => String(k).padStart(2, '0')
        const hh = m ? p2(Number(m[1])) : '09'
        const mm = m?.[2] ?? '00'
        const due = `${d0.getFullYear()}-${p2(d0.getMonth() + 1)}-${p2(d0.getDate())}T${hh}:${mm}:00+03:00`
        const rid = id('rm-')
        const r = { id: rid, kind: 'explicit', text, due, when_text: when, status: 'scheduled', created_at: now(), deliveries: [] }
        reminders.set(rid, r)
        return r
      }
      case 'reminder_cancel': {
        const r = reminders.get(a.id as string)
        if (!r) throw err('not_found', `no reminder ${String(a.id)}`)
        if (!['scheduled', 'held', 'folded'].includes(r.status as string)) throw err('conflict', 'already delivered')
        r.status = 'cancelled'
        r.reason = 'user'
        return r
      }
      case 'goal_nudges':
        goalOf(a.id)
        return goalNudges.get(a.id as string) ?? {}
      case 'set_goal_nudges': {
        goalOf(a.id)
        const n = a.nudges as Rec
        const TONES = ['neutral', 'supportive', 'business', 'coach']
        if (n.tone && !TONES.includes(n.tone)) throw err('invalid_request', `unknown tone ${n.tone}`)
        goalNudges.set(a.id as string, n)
        return n
      }
      // ---- settings sections ----
      case 'set_setting': {
        const KEYS = [
          'ui.language',
          'telegram.enabled',
          'modules.productivity.review_day',
          'modules.productivity.review_time',
          'modules.productivity.brief_time',
          'nudges.tone',
          'nudges.stalled_after_days',
          'nudges.stalled_frequency',
          'nudges.action_reminders',
          'nudges.action_lead_min',
          'nudges.channels',
          'nudges.quiet_hours.from',
          'nudges.quiet_hours.to',
          'nudges.quiet_days',
          'nudges.daily_limit',
          'backup.enabled',
          'mcp.allow_propose',
          'speech.voice',
          'speech.voice_en',
          'speech.rate',
          'voice_input.auto_send',
        ]
        const key = String(a.key)
        if (key === 'speech.rate' && !(Number(a.value) >= 80 && Number(a.value) <= 400))
          throw err('invalid_request', `speech.rate: ${String(a.value)} must be between 80 and 400 words per minute`)
        if (!KEYS.includes(key)) throw err('invalid_request', `the app cannot change \`${key}\``)
        if (key === 'nudges.tone' && !['neutral', 'supportive', 'business', 'coach'].includes(a.value as string))
          throw err('invalid_request', `nudges.tone: unknown variant \`${String(a.value)}\``)
        if (/_time$|quiet_hours/.test(key) && a.value !== null && !/^\d{2}:\d{2}$/.test(String(a.value)))
          throw err('invalid_request', `${key}: expected HH:MM`)
        const parts = key.split('.')
        let o = settings.values as Rec
        for (const k of parts.slice(0, -1)) o = (o[k] ??= {}) as Rec
        o[parts[parts.length - 1]] = a.value
        return view()
      }
      case 'telegram_status':
        return { ...tg }
      case 'telegram_link': {
        const bot = (tg.bot as { username?: string } | null)?.username ?? null
        tg.pairing_pending = true
        return {
          code: 'K7Q29F',
          expires_at: '2026-11-01T10:10:00+03:00',
          bot_username: bot,
          link: bot ? `https://t.me/${bot}?start=K7Q29F` : null,
          qr_svg: bot ? '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4"><path fill="currentColor" d="M0 0h1v1H0zM2 0h1v1H2zM1 1h1v1H1zM0 2h1v1H0zM3 3h1v1H3z"/></svg>' : null,
        }
      }
      case 'telegram_unpair': {
        const was = Boolean(tg.paired)
        Object.assign(tg, { paired: false, owner: null })
        return was
      }
      case 'telegram_pair':
        return { code: '482913', expires_at: '2026-11-01T10:10:00+03:00', bot_username: 'little_helper_bot' }
      case 'backup_status':
        return {
          dir: '/data/backup',
          initialized: true,
          last_commit: { id: 'abc123', message: 'memory: 3 facts', time: '2026-11-01T08:00:00+03:00' },
          pending: false,
          commit_in_s: null,
          remote: null,
          unpushed: 0,
          push_error: null,
          last_push: null,
          error: null,
          include_private: false,
          ...opts.backup,
        }
      case 'backup_now':
        return { committed: true, commit: { id: 'def456', message: 'memory', time: now() }, facts: facts.size, entities: 0, private_excluded: 0, pushing: false }
      case 'brief_today':
        return opts.brief
          ? { id: 'br-1', date: opts.brief.created_at.slice(0, 10), trigger: 'scheduled', tone: 'neutral', source: 'model', ...opts.brief }
          : null
      case 'workspaces_list':
        return [...workspaces.values()].map((d) => d.workspace)
      case 'workspace_get':
        return wsOf(a.id)
      case 'workspace_create': {
        const r = (a.request ?? {}) as Record<string, unknown> & { variables?: Record<string, string> }
        const name = String(r.name ?? '').trim()
        if (!name) throw err('invalid_request', 'empty project name')
        const tpl = templates.templates.find((x) => x.name === (r.template ?? 'general')) as { post_create?: string[] } | undefined
        if (!tpl) throw err('invalid_request', `unknown template ${String(r.template)}`)
        const location = String(r.location ?? templates.projects_root)
        const path = `${location.replace(/\/+$/, '')}/${String(r.folder ?? name.replace(/[/:]/g, '-'))}`
        if ([...workspaces.values()].some((d) => (d.workspace as Record<string, unknown>).path === path))
          throw err('conflict', `${path} is already a project`)
        const wid = id('ws-new-')
        const pending = r.approve_post_create ? [] : (tpl.post_create ?? [])
        const d = wsDetail({ workspace: { id: wid, name, path, template: r.template ?? 'general', created_at: now() }, post_create: pending })
        workspaces.set(wid, d)
        return {
          workspace: d.workspace,
          files: ['.lh/.gitignore', '.lh/memory/entities.jsonl', '.lh/memory/facts.jsonl', '.lh/project.yaml', 'AGENTS.md'],
          committed: true,
          post_create: pending,
          ran: r.approve_post_create ? (tpl.post_create ?? []).map((c) => ({ command: c, ok: true, output: '' })) : [],
        }
      }
      case 'workspace_adopt': {
        const r = (a.request ?? {}) as { path?: string; name?: string; confirm?: boolean }
        const path = String(r.path ?? '').trim().replace(/\/+$/, '')
        if (!path) throw err('invalid_request', 'empty folder path')
        if ([...workspaces.values()].some((d) => (d.workspace as Record<string, unknown>).path === path))
          throw err('conflict', `${path} is already a project`)
        const plan: Record<string, unknown> = {
          path,
          name: r.name ?? path.split('/').pop(),
          existing: false,
          git_repo: true,
          writes: ['.lh/.gitignore', '.lh/memory/entities.jsonl', '.lh/memory/facts.jsonl', '.lh/project.yaml'],
          facts_to_import: 0,
        }
        if (!r.confirm) return plan
        const d = wsDetail({ workspace: { id: id('ws-adopted-'), name: plan.name, path, created_at: now() } })
        workspaces.set(d.workspace.id, d)
        return { ...plan, workspace: d.workspace }
      }
      case 'workspace_rename': {
        const d = wsOf(a.id)
        const name = String(a.name ?? '').trim()
        if (!name) throw err('invalid_request', 'empty project name')
        d.workspace.name = name
        return d.workspace
      }
      case 'workspace_remove': {
        const d = wsOf(a.id)
        workspaces.delete(d.workspace.id as string)
        return { id: d.workspace.id, forgotten_facts: a.forgetMemory ? (d.facts as unknown[]).length : 0 }
      }
      case 'workspace_post_create': {
        const d = wsOf(a.id)
        const ran = a.approve ? d.post_create.map((c) => ({ command: c, ok: true, output: '' })) : []
        d.post_create = []
        return { ran }
      }
      case 'workspace_link_outcome':
      case 'workspace_unlink_outcome': {
        const d = wsOf(a.id)
        const linked = cmd === 'workspace_link_outcome'
        d.outcomes = d.outcomes.filter((o) => (o.project as Record<string, unknown>).id !== a.projectId)
        if (linked) {
          const p = (opts.projects ?? []).find((x) => x.id === a.projectId)
          if (!p) throw err('not_found', `project ${String(a.projectId)} not found`)
          d.outcomes.push({ project: { ...p, status: 'active', created_at: '2026-11-01T09:00:00Z', updated_at: '2026-11-01T09:00:00Z' }, open_actions: [] })
        }
        return { workspace_id: d.workspace.id, project_id: a.projectId, linked }
      }
      case 'workspace_open': {
        const d = wsOf(a.id)
        if (!['finder', 'terminal', 'vscode'].includes(String(a.target))) throw err('invalid_request', `unknown target ${String(a.target)}`)
        if (d.workspace.status === 'missing') throw err('missing', 'the project folder is not available')
        d.workspace.last_opened_at = now()
        return d.workspace
      }
      case 'templates_list':
        return templates
      case 'template_get': {
        const tpl = templates.templates.find((x) => x.name === a.name)
        if (!tpl) throw err('not_found', `no template ${String(a.name)}`)
        return tpl
      }
      case 'set_thread_workspace': {
        const th = threads.get(a.threadId as string)
        if (!th) throw err('not_found', 'no such thread')
        const d = a.workspaceId ? wsOf(a.workspaceId) : null
        th.workspace_id = (d?.workspace.id as string) ?? null
        th.workspace = (d?.workspace.name as string) ?? null
        // picking a workspace project clears the outcome (link-task-projects design §2)
        th.project_id = null
        th.project = null
        return { ...th }
      }
      case 'skills_list':
        return {
          skills: skills.map((s) => ({ ...s })),
          problems: [],
          sources: [
            { id: 'claude', label: 'Claude Code', location: '~/.claude/skills', available: true, skills: 1 },
            { id: 'codex', label: 'Codex', location: '~/.codex/skills', available: false },
            { id: 'https://github.com/iemanyakhin/little-helper-skills', label: 'little-helper-skills (git)', location: 'https://github.com/iemanyakhin/little-helper-skills', available: true },
          ],
        }
      case 'skills_import': {
        const src = String((a.request as Record<string, unknown>)?.source ?? '')
        if (!src.startsWith('/') && !src.startsWith('~') && !['claude', 'codex'].includes(src) && !src.includes('github'))
          throw err('invalid_request', `\`${src}\` is not an absolute folder, a known source or a git URL`)
        const name = src === 'claude' ? 'claude-skill' : src.split('/').filter(Boolean).pop() ?? 'skill'
        if (skills.some((s) => s.name === name)) return { installed: [], skipped: [{ path: name, name, reason: `skill \`${name}\` is already installed; use --force to replace it` }] }
        const s = { name, description: `Imported from ${src}.`, files: 1, bytes: 100, has_scripts: false, scope: 'user', path: `/data/skills/${name}`, origin: { source: src, kind: src === 'claude' ? 'claude' : 'git', imported_at: now() } }
        skills.push(s)
        return { installed: [s], skipped: [] }
      }
      case 'skill_remove': {
        const i = skills.findIndex((s) => s.name === a.name)
        if (i < 0) throw err('not_found', `no skill \`${String(a.name)}\` is installed`)
        skills.splice(i, 1)
        return { name: a.name, path: `/data/skills/${String(a.name)}` }
      }
      case 'mcp_servers':
        return { servers: mcpServers.map(mcpInfo) }
      case 'mcp_server_tools': {
        const s = mcpServers.find((x) => x.name === a.name)
        if (!s) throw err('not_found', `no MCP server \`${String(a.name)}\``)
        if (s.state !== 'connected') throw err('mcp_unavailable', `MCP server \`${String(a.name)}\` is unavailable: ${String(s.error)}`)
        return { server: mcpInfo(s), tools: s.toolList ?? [] }
      }
      case 'mcp_server_add': {
        const r = a.request as { name: string; config: Record<string, unknown> }
        if (!/^[a-z0-9][a-z0-9_-]{0,23}$/.test(r.name)) throw err('invalid_request', `invalid MCP server name \`${r.name}\``)
        if (mcpServers.some((s) => s.name === r.name)) throw err('conflict', `MCP server \`${r.name}\` already exists`)
        const target = r.config.transport === 'http' ? String(r.config.url) : [r.config.command, ...((r.config.args as string[]) ?? [])].join(' ')
        const s = { name: r.name, scope: 'user', transport: r.config.transport, target, enabled: true, state: 'connected', tools: 1, protocol: '2026-07-28', config: r.config, toolList: [{ name: 'ping', exposed: `mcp__${r.name}__ping`, description: 'Ping.', risk: 'read', hidden: false, risk_from: 'read_only_hint' }] }
        mcpServers.push(s)
        return mcpInfo(s)
      }
      case 'mcp_server_remove': {
        const i = mcpServers.findIndex((s) => s.name === a.name)
        if (i < 0) throw err('not_found', `no MCP server \`${String(a.name)}\``)
        mcpServers.splice(i, 1)
        return { name: a.name, file: '~/config/mcp.yaml' }
      }
      case 'routing_view':
        return { ...routing }
      case 'routing_save': {
        const p = a.policy as { budget?: { daily_usd?: number; monthly_usd?: number; on_exceeded?: string } }
        if (p.budget?.daily_usd != null && (!Number.isFinite(p.budget.daily_usd) || p.budget.daily_usd < 0)) throw err('invalid_request', 'budget.daily_usd must be a number ≥ 0')
        const spend = routing.spend as Record<string, unknown>
        routing = { ...routing, configured: true, policy: p, spend: { ...spend, daily_limit_usd: p.budget?.daily_usd, monthly_limit_usd: p.budget?.monthly_usd } }
        return { ...routing }
      }
      case 'search_all': {
        // lhd search_all: word starts only (ё = е, case forms by a crude ending cut)
        const q = String(a.query ?? '').trim()
        if (!q) throw err('invalid_request', 'empty query')
        const limit = Number(a.limit ?? 5)
        const words = (x: string) => x.toLowerCase().replaceAll('ё', 'е').split(/[^\p{L}\p{N}]+/u).filter(Boolean)
        const stem = (w: string) => (w.length > 4 ? w.replace(/(ами|ями|ого|его|ому|ему|ом|ем|ой|ей|а|я|у|ю|е|и|ы)$/, '') : w)
        const hit = (text: string) =>
          words(q).every((x) => words(text).some((w) => w === x || stem(w) === stem(x) || (x.length >= 2 && w.startsWith(x))))
        const groups: Record<string, unknown>[] = []
        const add = (gid: string, title: string, items: Record<string, unknown>[]) => {
          if (items.length) groups.push({ id: gid, title, items: items.slice(0, limit), total: items.length })
        }
        add(
          'people',
          'Люди',
          [...people.values()]
            .filter((p) => !p.merged_into && [p.name as string, ...((p.aliases as string[]) ?? [])].some(hit))
            .map((p) => ({ kind: 'person', id: p.id, title: p.name, subtitle: ((p.aliases as string[]) ?? []).join(', ') || null, private: !!p.private })),
        )
        add(
          'facts',
          'Память',
          [...facts.values()].filter((f) => !f.valid_to && hit(f.text as string)).map((f) => ({ kind: 'fact', id: f.id, title: f.text, private: !!f.private })),
        )
        add(
          'threads',
          'Разговоры',
          [...threads.values()].filter((th) => th.title && hit(th.title)).map((th) => ({ kind: 'thread', id: th.id, title: th.title })),
        )
        add(
          'tasks',
          'Дела',
          [...tasks.values()]
            .filter((x) => ['next', 'waiting', 'someday'].includes(x.status as string) && hit(x.title as string))
            .map((x) => ({ kind: 'task', id: x.id, title: x.title })),
        )
        return { query: q, groups }
      }
      case 'search_query':
        if (!String(a.query ?? '').trim()) throw err('invalid_request', 'empty query')
        return searchDocs(a)
      case 'index_status':
        return indexStatus()
      case 'index_add_root':
        indexRoots.push({ path: a.path, source: 'settings', exists: true, files: 0, errors: 0 })
        return indexStatus()
      case 'index_remove_root': {
        const i = indexRoots.findIndex((r) => r.path === a.path)
        if (i < 0) throw err('not_found', `${String(a.path)} is not in index.roots`)
        indexRoots.splice(i, 1)
        return indexStatus()
      }
      case 'index_rebuild':
        return indexStatus()
      case 'save_export': {
        // add-chat-diagrams: the Rust side writes ~/Downloads/<name>
        const name = String(a.name)
        if (!/\.(svg|png)$/i.test(name)) throw err('invalid_request', 'only svg, png can be saved')
        return `/Users/me/Downloads/${name}`
      }
      case 'search_open':
        if (!docs.some((f) => f.path === a.path)) throw err('not_found', `${String(a.path)} is not an indexed file`)
        return { path: a.path }
      case 'people_list': {
        const kind = (a.kind as string) || 'all'
        const q = String(a.q ?? '').trim().toLowerCase()
        const list = roots()
          .filter((e) => kind === 'all' || e.kind === kind)
          .filter((e) => !q || [...allNames(e), ...e.emails].some((n) => n.toLowerCase().includes(q)))
          .map(summary)
        return { people: list, today: peopleToday }
      }
      case 'person_get':
        return personDetail(resolvePerson(String(a.id)))
      case 'person_create': {
        const r = a.request as { name: string; kind?: string; aliases?: string[]; emails?: string[]; private?: boolean }
        if (!r.name?.trim()) throw err('invalid_request', 'empty name')
        return personDetail(newEntity(r))
      }
      case 'person_update': {
        const e = resolvePerson(String(a.id))
        Object.assign(e, a.patch as Record<string, unknown>)
        return personDetail(e)
      }
      case 'person_aliases': {
        const e = resolvePerson(String(a.id))
        const c = a.change as { add?: string[]; remove?: string[]; add_emails?: string[]; remove_emails?: string[] }
        for (const x of c.add ?? []) if (!allNames(e).includes(x)) e.aliases.push(x)
        e.aliases = e.aliases.filter((x) => !(c.remove ?? []).includes(x))
        for (const x of c.add_emails ?? []) {
          if (!/^[^@\s]+@[^@\s]+$/.test(x)) throw err('invalid_request', `invalid email \`${x}\``)
          if (!e.emails.includes(x)) e.emails.push(x)
        }
        e.emails = e.emails.filter((x) => !(c.remove_emails ?? []).includes(x))
        return personDetail(e)
      }
      case 'person_merge': {
        const into = resolvePerson(String(a.id))
        const from = resolvePerson(String(a.from))
        if (from.id === into.id) throw err('invalid_request', 'cannot merge a person into itself')
        from.merged_into = into.id
        into.aliases = [...into.aliases, ...allNames(from).filter((n) => !allNames(into).includes(n))]
        for (const f of from.facts) into.facts.push({ ...f, _from: from.id })
        for (const i of from.interactions) into.interactions.push({ ...i, _from: from.id })
        into.waiting.push(...from.waiting.map((w) => ({ ...w, _from: from.id })))
        return personDetail(into)
      }
      case 'person_split': {
        const m = ent(String(a.id))
        if (!m?.merged_into) throw err('invalid_request', 'not a merged entity')
        const root = ent(m.merged_into)!
        delete m.merged_into
        root.aliases = root.aliases.filter((n) => !allNames(m).includes(n))
        root.facts = root.facts.filter((f) => f._from !== m.id)
        root.interactions = root.interactions.filter((i) => i._from !== m.id)
        root.waiting = root.waiting.filter((w) => w._from !== m.id)
        return personDetail(m)
      }
      case 'person_delete': {
        const e = resolvePerson(String(a.id))
        const group = [...people.values()].filter((x) => x === e || (x as Ent).merged_into === e.id) as Ent[]
        for (const g of group) people.delete(g.id)
        deletedPeople.set(e.id, group)
        return {
          id: e.id,
          name: e.name,
          deleted_at: '2026-12-03T09:00:00Z',
          restore_until: a.now ? undefined : '2026-12-10T09:00:00Z',
          facts: e.facts.length,
          interactions_removed: e.interactions.length,
          interactions_detached: 0,
        }
      }
      case 'person_restore': {
        const group = deletedPeople.get(String(a.id))
        if (!group) throw err('not_found', `no deleted person ${String(a.id)} to restore`)
        deletedPeople.delete(String(a.id))
        for (const g of group) people.set(g.id, g)
        return personDetail(ent(String(a.id))!)
      }
      case 'person_note': {
        const e = resolvePerson(String(a.id))
        const n = a.note as { text: string; private?: boolean }
        if (!n.text?.trim()) throw err('invalid_request', 'empty note')
        return personFact(e, n.text.trim(), n.private ?? true)
      }
      case 'interaction_add': {
        const r = a.request as { kind?: string; people: string[]; date?: string; when?: string; note?: string }
        const ps = r.people.map(resolvePerson)
        return addInteraction(ps, r.kind ?? 'conversation', whenDate(r.when, r.date), r.note ?? '')
      }
      case 'interaction_delete': {
        let found = false
        for (const e of people.values()) {
          const x = e as Ent
          const before = x.interactions.length
          x.interactions = x.interactions.filter((i) => i.id !== a.id)
          found ||= x.interactions.length !== before
        }
        if (!found) throw err('not_found', `no interaction \`${String(a.id)}\``)
        return { id: a.id, deleted: true }
      }
      case 'people_capture': {
        const text = String(a.text ?? '').trim()
        if (!text) throw err('invalid_request', 'empty text')
        // a scripted model: capitalised words after the first are names; «, он …» is a fact
        const words = text.split(/[\s,.!?]+/).slice(1).filter((w) => /^\p{Lu}/u.test(w))
        const ps = words.map((w) => {
          const hits = stemMatches(w)
          return hits.length === 1 ? { name: hits[0].name, id: hits[0].id, candidates: [] } : { name: w, candidates: hits.map((h) => ({ id: h.id, name: h.name })) }
        })
        const fact = /,\s*(?:он|она)\s+(.+)$/u.exec(text)?.[1]
        const p = {
          id: id('pp-'),
          text,
          kind: /встрет|встреч/u.test(text) ? 'meeting' : 'conversation',
          date: whenDate(/вчера/iu.test(text) ? 'вчера' : undefined),
          ...(/вчера/iu.test(text) ? { when: 'вчера' } : {}),
          people: ps,
          note: text,
          facts: fact && ps.length ? [{ person: 0, text: fact }] : [],
          source: { type: 'manual' },
          model: 'fake/echo',
          created_at: now(),
        }
        proposals.push(p)
        return p
      }
      case 'people_proposals':
        return { proposals }
      case 'people_proposal_accept': {
        const i = proposals.findIndex((x) => x.id === a.id)
        if (i < 0) throw err('not_found', `no proposal \`${String(a.id)}\``)
        const p = proposals[i] as { kind: string; date: string; note: string; people: { name: string; id?: string; candidates: { id: string }[] }[]; facts: { person: number; text: string }[]; source: unknown }
        const r = a.request as { people?: { id?: string; name: string }[]; kind?: string; date?: string; note?: string; facts?: { person: number; text: string }[] }
        const choices = r.people ?? p.people.map((x) => ({ id: x.id, name: x.name }))
        p.people.forEach((x, j) => {
          if (x.candidates.length > 1 && !choices[j]) throw err('ambiguous', `choose who «${x.name}» is`)
        })
        const created: { id: string; name: string }[] = []
        const ents = choices.map((c) => {
          if (c.id) return resolvePerson(c.id)
          const e = newEntity({ name: c.name })
          created.push({ id: e.id, name: e.name })
          return e
        })
        const interaction = addInteraction(ents, r.kind ?? p.kind, whenDate(undefined, r.date ?? p.date), r.note ?? p.note, p.source)
        const facts = (r.facts ?? p.facts).map((f) => personFact(ents[f.person], f.text, true, p.source))
        proposals.splice(i, 1)
        return { interaction, created, facts }
      }
      case 'people_proposal_reject': {
        const i = proposals.findIndex((x) => x.id === a.id)
        if (i < 0) throw err('not_found', `no proposal \`${String(a.id)}\``)
        proposals.splice(i, 1)
        return { id: a.id, rejected: true }
      }
      case 'stt_model_status':
        return sttStatus()
      case 'stt_model_download':
        if (stt.state !== 'ready') {
          stt.state = 'downloading'
          stt.downloaded = 0
        }
        return sttStatus()
      case 'stt_transcribe': {
        if (stt.state !== 'ready') throw err('stt_model_missing', 'the speech model is not downloaded')
        if (!a.audio) throw err('bad_audio', 'the recording is empty')
        if (stt.error) throw err(stt.error, 'fake stt failure')
        await sleep(delay)
        return {
          text: stt.text,
          language: 'ru',
          duration_ms: 1800,
          elapsed_ms: 400,
          engine: 'local/whisper',
          model: 'small',
          route: { model: 'local/whisper', class: 'stt' },
        }
      }
      // ---- plan (add-gantt) ----
      case 'plan_get':
        return structuredClone(planOf(`${String(a.scope)}:${String(a.id)}`))
      case 'plan_task_change': {
        const found = planWith((p) => p.bars.some((b: Rec) => b.id === a.id))
        if (!found) throw err('not_found', `task ${String(a.id)}`)
        const [key, p] = found
        const before = JSON.stringify(p)
        const b = p.bars.find((x: Rec) => x.id === a.id)
        const ch = a.change as Rec
        if (ch.planned_start) {
          const d = dayDiff(b.start, ch.planned_start)
          b.start = ch.planned_start
          b.end = shiftDay(b.end, d)
          b.start_from = 'planned'
        }
        if (ch.due) {
          if (!ch.planned_start) b.end = ch.due < b.start ? b.start : ch.due
          b.due = ch.due
        }
        return planChanged(key, before, `Перенёс «${b.title}»`, { id: b.id, title: b.title })
      }
      case 'plan_link': {
        const found = planWith((p) => p.bars.some((b: Rec) => b.id === a.taskId))
        if (!found) throw err('not_found', `task ${String(a.taskId)}`)
        const [key, p] = found
        const before = JSON.stringify(p)
        const same = (l: Rec) => l.to === a.taskId && l.from === a.blockedBy
        if (a.action === 'add' || a.action === 'confirm') {
          if (p.links.some((l: Rec) => l.from === a.taskId && l.to === a.blockedBy && l.status === 'confirmed'))
            throw err('dependency_cycle', 'that closes a loop')
          p.links = p.links.filter((l: Rec) => !same(l))
          p.links.push({ from: a.blockedBy, to: a.taskId, status: 'confirmed' })
          const b = p.bars.find((x: Rec) => x.id === a.taskId)
          b.blocked_by = [...(b.blocked_by ?? []), a.blockedBy]
          return planChanged(key, before, `«${b.title}» ждёт`)
        }
        if (a.action === 'reject') {
          p.links = p.links.filter((l: Rec) => !(same(l) && l.status === 'proposed'))
          return { rejected: true }
        }
        if (a.action === 'remove') {
          p.links = p.links.filter((l: Rec) => !same(l))
          return planChanged(key, before, 'Убрал зависимость')
        }
        throw err('invalid_request', `unknown link action ${String(a.action)}`)
      }
      case 'plan_milestone_add': {
        const m = a.milestone as Rec
        const found = planWith((p) => p.projects.some((x: Rec) => x.id === m.project_id))
        if (!found) throw err('invalid_request', 'unknown outcome')
        const ms = { id: id('ms'), kind: 'milestone', title: m.title, date: m.date, done: false, editable: true, owner_id: m.project_id }
        found[1].milestones.push(ms)
        return ms
      }
      case 'plan_milestone_change':
      case 'plan_kr_date': {
        const found = planWith((p) => p.milestones.some((x: Rec) => x.id === a.id))
        if (!found) throw err('not_found', `milestone ${String(a.id)}`)
        const [key, p] = found
        const before = JSON.stringify(p)
        const m = p.milestones.find((x: Rec) => x.id === a.id)
        m.date = cmd === 'plan_kr_date' ? a.dueDate : ((a.patch as Rec).date ?? m.date)
        return planChanged(key, before, `Веха «${m.title}»: ${m.date}`)
      }
      case 'plan_milestone_delete': {
        const found = planWith((p) => p.milestones.some((x: Rec) => x.id === a.id))
        if (!found) throw err('not_found', `milestone ${String(a.id)}`)
        const [key, p] = found
        const before = JSON.stringify(p)
        p.milestones = p.milestones.filter((x: Rec) => x.id !== a.id)
        return planChanged(key, before, 'Удалил веху')
      }
      // ---- flows (add-reflection-sankey) ----
      case 'flows_get': {
        const q = a.query as Rec
        const empty = { period: q.period, from: '2026-11-30', to: '2026-12-06', label: '30 ноя – 6 дек 2026', measure: q.measure, view: q.view, nodes: [], links: [], totals: [], total: 0 }
        const v = flowsView ? structuredClone(flowsView) : { current: empty, unassigned: [], projects: [] }
        v.current.measure = q.measure
        v.current.view = q.view
        if (!q.compare) delete v.previous
        else if (!v.previous) v.previous = { ...empty, from: '2026-11-23', to: '2026-11-29', label: '23–29 ноя 2026' }
        return v
      }
      case 'flows_observe': {
        const v = flowsView?.current as Rec | undefined
        return { text: v && v.total > 0 ? `Всего за ${String(v.label)}: ${String(v.total)} ч.` : 'За этот период нет отмеченных активностей.', source: 'template' }
      }
      case 'flow_rules':
        return { rules: [] }
      case 'flow_rule_add': {
        const r = a.rule as Rec
        if (flowsView) flowsView.unassigned = (flowsView.unassigned as Rec[]).filter((m) => m.title !== r.value)
        return { id: id('rule'), ...r, created_at: now() }
      }
      case 'flow_rule_delete':
        return null
      default:
        throw err('failed', `fake: unknown command ${cmd}`)
    }
  }

  const handle: FakeHandle = {
    stt,
    recorder: rec,
    calls,
    facts,
    candidates,
    settings,
    threads,
    events,
    inbox,
    suggestions,
    tasks,
    workspaces,
    people,
    reminders,
    goalNudges,
    review: opts.review ?? null,
    running: opts.running ?? true,
    secrets,
    telegram: tg,
    missing,
    speech,
    spoken,
    emit(name, payload) {
      for (const cb of listeners.get(name) ?? []) cb({ payload })
    },
  }

  class Channel {
    onmessage: (i: unknown) => void = () => {}
  }

  w.__LH_FAKE__ = handle
  w.__TAURI__ = {
    core: {
      Channel,
      invoke(cmd: string, a?: Record<string, unknown>) {
        calls.push([cmd, a ?? {}])
        // results are copies, as over IPC
        return call(cmd, a ?? {}).then((r) => (r === undefined ? null : JSON.parse(JSON.stringify(r))))
      },
    },
    event: {
      listen(name: string, cb: (e: { payload: unknown }) => void) {
        const set = listeners.get(name) ?? new Set()
        set.add(cb)
        listeners.set(name, set)
        return Promise.resolve(() => set.delete(cb))
      },
    },
  }
  return handle
}
