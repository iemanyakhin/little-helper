// «Расширения» screen data (spec: desktop-extensions): skills, MCP servers, routing and budget.
// Wire types: lh-proto `skills`, `mcp`, `routing`.

export interface SkillOrigin {
  source: string
  kind: string
  commit?: string
  path?: string
  imported_at: string
}

export interface SkillInfo {
  name: string
  description: string
  license?: string
  allowed_tools?: string[]
  files: number
  bytes: number
  has_scripts: boolean
  scope: 'user' | 'project'
  path: string
  origin?: SkillOrigin
  warnings?: string[]
}

export interface SkillProblem {
  path: string
  name?: string
  reason: string
}

export interface SkillSource {
  id: string
  label: string
  location: string
  available: boolean
  skills?: number
}

export interface SkillList {
  skills: SkillInfo[]
  problems: SkillProblem[]
  sources: SkillSource[]
}

export interface ImportReport {
  installed: SkillInfo[]
  skipped: SkillProblem[]
}

export interface McpServerConfig {
  transport: 'stdio' | 'http'
  command?: string
  args?: string[]
  env?: Record<string, string>
  url?: string
  headers?: Record<string, string>
  enabled?: boolean
  tools?: Record<string, string>
}

export interface McpServerInfo {
  name: string
  scope: 'user' | 'project'
  workspace?: string
  transport: string
  target: string
  enabled: boolean
  state: 'connected' | 'not_connected' | 'error' | 'disabled'
  error?: string
  tools: number
  protocol?: string
  server?: string
  missing_secrets?: string[]
  config: McpServerConfig
}

export interface McpToolInfo {
  name: string
  exposed: string
  description: string
  risk: 'read' | 'write' | 'external'
  hidden: boolean
  risk_from: 'rule' | 'read_only_hint' | 'default'
}

export interface RoutingPolicy {
  classes?: Record<string, string[]>
  tasks?: Record<string, string>
  budget?: { daily_usd?: number; monthly_usd?: number; on_exceeded?: 'downgrade' | 'block' }
  keys?: Record<string, string>
}

export interface RouteDecision {
  model?: string
  requested: string
  class?: string
  task: string
  origin: string
  steps: { rule: string; detail: string }[]
  downgraded: boolean
  notice?: string
  at?: string
}

export interface RoutingView {
  file: string
  configured: boolean
  policy: RoutingPolicy
  task_classes: Record<string, string>
  key_terms: Record<string, string>
  spend: { today_usd: number; month_usd: number; daily_limit_usd?: number; monthly_limit_usd?: number; exceeded: boolean; unpriced?: string[] }
  recent: RouteDecision[]
}

declare module '@/lib/api' {
  interface Commands {
    skills_list: [undefined, SkillList]
    skills_import: [{ request: { source: string; only?: string[]; force?: boolean } }, ImportReport]
    skill_remove: [{ name: string }, { name: string; path: string }]
    mcp_servers: [undefined, { servers: McpServerInfo[] }]
    mcp_server_add: [{ request: { name: string; config: McpServerConfig; replace?: boolean } }, McpServerInfo]
    mcp_server_remove: [{ name: string }, { name: string; file: string }]
    mcp_server_tools: [{ name: string }, { server: McpServerInfo; tools: McpToolInfo[] }]
    routing_view: [undefined, RoutingView]
    routing_save: [{ policy: RoutingPolicy }, RoutingView]
  }
}

export const ex = {
  nav: 'Навыки и подключения',
  title: 'Навыки и подключения',
  lead: 'Навыки и MCP-серверы, которыми пользуется ассистент, и правила выбора модели с бюджетом.',
  skills: 'Навыки',
  skillsLead: 'Папки SKILL.md в формате Claude Code, Codex и Hermes. Ассистент видит их названия и загружает нужный навык сам.',
  noSkills: 'Навыков пока нет. Добавьте их из папки другого агента или из git.',
  scripts: 'скрипты',
  project: 'проект',
  importFrom: 'Добавить навыки из',
  sourceField: 'Папка или git-адрес',
  sourcePlaceholder: '~/skills или github:владелец/репозиторий',
  importBtn: 'Добавить',
  importing: 'Добавляю…',
  imported: (n: number) => `Добавлено навыков: ${n}`,
  skipped: (name: string, reason: string) => `Пропущен ${name}: ${reason}`,
  remove: 'Удалить',
  removeConfirm: (name: string) => `Удалить навык «${name}»? Папка навыка будет удалена.`,
  removed: (name: string) => `Удалено: ${name}`,
  mcp: 'MCP-серверы',
  mcpLead: 'Инструменты внешних сервисов. Чтение без вопросов, всё остальное — с вашим разрешением.',
  noMcp: 'MCP-серверов нет.',
  state: {
    connected: 'подключён',
    not_connected: 'не подключался',
    error: 'ошибка',
    disabled: 'выключен',
  } as Record<string, string>,
  toolsCount: (n: number) => `инструментов: ${n}`,
  showTools: 'Инструменты',
  hideTools: 'Скрыть инструменты',
  risk: { read: 'чтение', write: 'запись', external: 'внешнее' } as Record<string, string>,
  hidden: 'скрыт',
  missingSecret: (a: string) => `нет секрета ${a}: lh secret set ${a}`,
  addMcp: 'Добавить сервер',
  mcpName: 'Имя',
  mcpTarget: 'Команда или https-адрес',
  mcpTargetHint: 'Команда запускается без оболочки: npx -y @modelcontextprotocol/server-filesystem ~/Documents',
  mcpAdded: (n: string) => `Сервер ${n} добавлен`,
  mcpRemoveConfirm: (n: string) => `Удалить MCP-сервер «${n}»?`,
  routing: 'Маршрутизация и бюджет',
  routingLead: 'Какая модель отвечает в каждой задаче, и сколько можно потратить.',
  noPolicy: 'Файла политики нет: модели берутся из настройки «Модель по умолчанию».',
  classes: 'Классы моделей',
  spendToday: 'Сегодня',
  spendMonth: 'За месяц',
  of: 'из',
  exceeded: 'Лимит достигнут',
  daily: 'Лимит в день, $',
  monthly: 'Лимит в месяц, $',
  onExceeded: 'Когда лимит достигнут',
  downgrade: 'брать модели без цены',
  block: 'отказывать',
  save: 'Сохранить',
  saved: 'Бюджет сохранён',
  recent: 'Последние решения',
  noRecent: 'Решений ещё не было.',
  keyTerms: 'Условия ключей',
  term: { interactive: 'только в разговоре', agent: 'разговор и задачи', any: 'любые задачи' } as Record<string, string>,
}
