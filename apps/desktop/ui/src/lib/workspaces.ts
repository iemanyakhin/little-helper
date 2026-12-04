// Workspace projects («Проекты»: a folder + project memory + AGENTS.md) and templates
// (specs: desktop-projects, workspace-links; daemon API `/v1/workspaces`, `/v1/templates`;
// wire types: lh-proto `workspaces`). Task projects (outcomes) are «Результаты» here.

import type { MemoryFact, Project, TaskItem, Thread } from '@/lib/api'
import { plural } from '@/strings'

export interface Workspace {
  id: string
  name: string
  path: string
  template?: string
  created_at: string
  last_opened_at?: string
  /** `ok`, `missing` or `mismatch`. */
  status: string
  memory_scope: string
}

export interface GitStatus {
  repo: boolean
  branch?: string
  clean: boolean
  changed: number
  remote?: string
  last_commit?: string
}

export interface LinkedOutcome {
  project: Project
  open_actions: TaskItem[]
}

export interface LinkedGoal {
  id: string
  title: string
  status: string
}

export interface WorkspaceDetail {
  workspace: Workspace
  policy: { privacy: string; default_model: string }
  skills: string[]
  git: GitStatus
  agents_md?: string
  facts: MemoryFact[]
  outcomes: LinkedOutcome[]
  goals: LinkedGoal[]
  threads: Thread[]
  post_create: string[]
}

export interface NewWorkspace {
  name: string
  template?: string
  location?: string
  folder?: string
  variables?: Record<string, string>
  approve_post_create?: boolean
}

export interface CommandResult {
  command: string
  ok: boolean
  output: string
}

export interface CreatedWorkspace {
  workspace: Workspace
  files: string[]
  committed: boolean
  post_create: string[]
  ran?: CommandResult[]
}

export interface AdoptRequest {
  path: string
  name?: string
  confirm?: boolean
}

export interface AdoptPlan {
  path: string
  name: string
  existing: boolean
  git_repo: boolean
  writes: string[]
  facts_to_import: number
  workspace?: Workspace
}

export interface TemplateVariable {
  name: string
  prompt?: string
  default?: string
}

export interface TemplateInfo {
  name: string
  /** `builtin`, `local`, `path` or `git`. */
  source: string
  description: string
  variables: TemplateVariable[]
  skills: string[]
  post_create: string[]
  suggested_location?: string
  files?: string[]
}

export interface TemplateList {
  templates: TemplateInfo[]
  projects_root: string
}

export type OpenTarget = 'finder' | 'terminal' | 'vscode'

declare module '@/lib/api' {
  interface Commands {
    workspaces_list: [undefined, Workspace[]]
    workspace_get: [{ id: string }, WorkspaceDetail]
    workspace_create: [{ request: NewWorkspace }, CreatedWorkspace]
    workspace_adopt: [{ request: AdoptRequest }, AdoptPlan]
    workspace_rename: [{ id: string; name: string }, Workspace]
    workspace_remove: [{ id: string; forgetMemory?: boolean }, { id: string; forgotten_facts: number }]
    workspace_post_create: [{ id: string; approve: boolean }, { ran: CommandResult[] }]
    workspace_link_outcome: [{ id: string; projectId: string }, { workspace_id: string; project_id: string; linked: boolean }]
    workspace_unlink_outcome: [{ id: string; projectId: string }, { workspace_id: string; project_id: string; linked: boolean }]
    workspace_open: [{ id: string; target: OpenTarget }, Workspace]
    templates_list: [undefined, TemplateList]
    template_get: [{ name: string }, TemplateInfo]
    set_thread_workspace: [{ threadId: string; workspaceId: string | null }, Thread]
  }
}

/** A date of an RFC 3339 instant, as «2 дек.». */
export function dayOf(iso?: string | null): string {
  if (!iso) return '—'
  const d = new Date(iso)
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleDateString('ru-RU', { day: 'numeric', month: 'short' })
}

/** Texts of the Projects screens. */
export const pj = {
  nav: 'Проекты',
  title: 'Проекты',
  lead: (n: number) => (n ? `${n} ${plural(n, 'проект', 'проекта', 'проектов')}` : 'Пока нет проектов'),
  empty:
    'Проект — это папка с вашими файлами, своей памятью и инструкциями для помощника в AGENTS.md. ' +
    'Создайте новый по шаблону или добавьте папку, которая у вас уже есть.',
  newProject: 'Новый проект',
  addFolder: 'Добавить папку',
  back: 'Проекты',
  template: 'Шаблон',
  noTemplate: 'без шаблона',
  path: 'Папка',
  git: 'Git',
  opened: 'Открыт',
  never: 'ещё не открывался',
  lastOpened: (d: string) => `открыт ${d}`,
  status: (s: string): [string, 'success' | 'warning' | 'danger' | 'neutral'] | null =>
    s === 'missing' ? ['Папка недоступна', 'danger'] : s === 'mismatch' ? ['Другой проект в папке', 'warning'] : null,
  gitBadge: (g: { repo: boolean; clean: boolean } | null): [string, 'success' | 'warning' | 'neutral'] =>
    !g || !g.repo ? ['Без git', 'neutral'] : g.clean ? ['Чисто', 'success'] : ['Есть изменения', 'warning'],
  clean: 'Чисто',
  dirty: 'Есть изменения',
  noRepo: 'Не git-репозиторий',
  branch: 'Ветка',
  remote: 'Удалённый репозиторий',
  noRemote: 'нет',
  changed: (n: number) => `${n} ${plural(n, 'изменённый файл', 'изменённых файла', 'изменённых файлов')}`,
  lastCommit: 'Последний коммит',
  privacy: 'Приватность',
  localOnly: 'только локальные модели',
  openFinder: 'Открыть в Finder',
  openTerminal: 'Терминал',
  openVsCode: 'VS Code',
  opening: 'Открываю…',
  overview: 'О проекте',
  facts: 'Память проекта',
  noFacts: 'Фактов проекта пока нет. Помощник запоминает их в разговорах этого проекта.',
  privateFact: 'приватный',
  outcomes: 'Результаты',
  noOutcomes: 'Нет связанных результатов. Привяжите результат, чтобы видеть здесь его действия.',
  noActions: 'Нет открытых действий',
  linkOutcome: 'Привязать результат',
  link: 'Привязать',
  unlink: (o: string) => `Отвязать «${o}»`,
  goals: 'Цели',
  noGoals: 'Нет целей, связанных с результатами проекта.',
  threads: 'Разговоры',
  noThreads: 'Разговоров в этом проекте пока нет.',
  postCreate: 'Команды после создания',
  postCreateLead: 'Шаблон предлагает выполнить в папке проекта эти команды. Они не запускались.',
  run: 'Выполнить',
  cancelCommands: 'Отменить',
  ran: (ok: number, n: number) => `Выполнено команд: ${ok} из ${n}.`,
  rename: 'Переименовать',
  renameLabel: 'Новое название',
  save: 'Сохранить',
  cancel: 'Отмена',
  remove: 'Убрать из списка',
  removeTitle: (n: string) => `Убрать «${n}» из списка?`,
  removeText: 'Проект пропадёт из Little Helper. Папка и все файлы в ней останутся на месте — их можно добавить снова.',
  removed: (n: string) => `Проект «${n}» убран из списка. Файлы остались в папке.`,
  forgetMemory: (n: number) => `Стереть и память проекта (${n} ${plural(n, 'факт', 'факта', 'фактов')})`,
  forgetMemoryHint: 'Иначе факты останутся в «Памяти». Копия в папке проекта (.lh/memory) не меняется.',
  memoryErased: (n: number) => `Память проекта стёрта: ${n} ${plural(n, 'факт', 'факта', 'фактов')}.`,
  // New project dialog
  newTitle: 'Новый проект',
  newLead: 'Выберите шаблон: он создаст папку с файлами, AGENTS.md и памятью проекта.',
  templates: 'Шаблон',
  name: 'Название',
  namePh: 'Отчёт',
  location: 'Где создать',
  locationHint: (folder: string) => `Папка проекта: ${folder}`,
  variables: 'Параметры шаблона',
  commands: 'Команды после создания',
  runAfter: 'Выполнить после создания',
  runAfterHint: 'Без отметки команды останутся на странице проекта — их можно выполнить позже.',
  create: 'Создать',
  creating: 'Создаю…',
  source: (s: string) => (s === 'builtin' ? 'встроенный' : s === 'local' ? 'сохранённый' : s),
  // Add folder dialog
  adoptTitle: 'Добавить папку',
  adoptLead: 'Укажите папку, которая уже есть на диске. Сначала покажу, что будет добавлено.',
  adoptPath: 'Путь к папке',
  adoptPathPh: '~/Projects/my-app',
  showPlan: 'Показать план',
  planWrites: 'Будет добавлено в .lh/',
  planNothing: 'Ничего добавлять не нужно',
  planFacts: (n: number) =>
    n ? `Будет загружено ${n} ${plural(n, 'факт', 'факта', 'фактов')} памяти проекта.` : 'Фактов для загрузки нет.',
  planExisting: 'В папке уже есть проект Little Helper — его id и память сохранятся.',
  planGit: (repo: boolean) => (repo ? 'Это git-репозиторий.' : 'Это не git-репозиторий.'),
  planUntouched: 'Файлы проекта не меняются.',
  adopt: 'Добавить',
  // Composer picker
  pickerProjects: 'Проекты',
  pickerOutcomes: 'Результаты',
}
