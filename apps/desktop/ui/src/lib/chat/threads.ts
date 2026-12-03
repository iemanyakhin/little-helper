// Chat organization (change add-chat-organization; prototype v2 chat.html, project.html):
// threads grouped by project with «Без проекта» last, pinned on top, the archive, search, and
// the «…» actions. Wire: lh-proto `ThreadQuery`, `ThreadPatch`, `ThreadDeleted`.

import type { Thread } from '@/lib/api'
import { plural } from '@/strings'

/** `GET /v1/threads` filters (absent: current threads, neither archived nor deleted). */
export interface ThreadQuery {
  /** Workspace project id, or `none`. */
  project?: string
  archived?: boolean
  deleted?: boolean
  q?: string
}

/** What `thread_update` changes; `workspaceId: ''` moves the thread out of its project. */
export interface ThreadChange {
  title?: string
  pinned?: boolean
  archived?: boolean
  workspaceId?: string
}

export interface ThreadDeleted {
  id: string
  deleted_at: string
  purge_at: string
}

declare module '@/lib/api' {
  interface Commands {
    threads_query: [{ query?: ThreadQuery }, Thread[]]
    thread_update: [{ threadId: string; change: ThreadChange }, Thread]
    thread_delete: [{ threadId: string }, ThreadDeleted]
    thread_restore: [{ threadId: string }, Thread]
  }
}

/** Value of the project filter for threads without a project. */
export const NO_PROJECT = 'none'

/** App event: the daemon announced `threads_changed`. */
export const THREADS_CHANGED_EVENT = 'threads-changed'

export const isTelegram = (t: Thread) => t.source === 'telegram'

export interface ThreadGroup {
  /** Workspace id, or null for «Без проекта». */
  id: string | null
  name: string
  threads: Thread[]
}

/**
 * The list as the prototype draws it: «Закреплённые» first, then one group per project in
 * the order of `projects` (projects the thread list names but `projects` lacks follow, by
 * name), «Без проекта» last; inside a group the daemon's order (newest first) is kept.
 * Empty groups are left out.
 */
export function groupThreads(threads: Thread[], projects: { id: string; name: string }[]): { pinned: Thread[]; groups: ThreadGroup[] } {
  const pinned = threads.filter((t) => t.pinned)
  const rest = threads.filter((t) => !t.pinned)
  const order = projects.map((p) => ({ id: p.id, name: p.name }))
  for (const t of rest) {
    if (t.workspace_id && !order.some((p) => p.id === t.workspace_id)) order.push({ id: t.workspace_id, name: t.workspace ?? '—' })
  }
  const groups: ThreadGroup[] = order
    .map((p) => ({ id: p.id, name: p.name, threads: rest.filter((t) => t.workspace_id === p.id) }))
    .filter((g) => g.threads.length > 0)
  const none = rest.filter((t) => !t.workspace_id)
  if (none.length) groups.push({ id: null, name: ch.noProject, threads: none })
  return { pinned, groups }
}

/** «Сегодня 13:12» → «13:12», older → «2 дек.», another year → «2 дек. 2025 г.». */
export function whenShort(iso: string, now = new Date()): string {
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return ''
  const sameDay = d.toDateString() === now.toDateString()
  if (sameDay) return d.toLocaleTimeString('ru-RU', { hour: '2-digit', minute: '2-digit' })
  const opts: Intl.DateTimeFormatOptions = d.getFullYear() === now.getFullYear() ? { day: 'numeric', month: 'short' } : { day: 'numeric', month: 'short', year: 'numeric' }
  return d.toLocaleDateString('ru-RU', opts)
}

/** «ChatGPT · облако» / «На этом Mac» for Simple mode; the address itself in Extended. */
export function modelName(model: string | null | undefined): string {
  if (!model) return '—'
  const provider = model.split('/')[0]
  if (provider === 'ollama') return 'На этом Mac'
  if (provider === 'chatgpt' || provider === 'openai') return 'ChatGPT · облако'
  const name = provider.charAt(0).toUpperCase() + provider.slice(1)
  return `${name} · облако`
}

export const isLocalModel = (model: string | null | undefined) => (model ?? '').split('/')[0] === 'ollama'

/** Russian copy of the chat list, the «…» menu and the project chip. */
export const ch = {
  list: 'Разговоры',
  newChat: 'Новый чат',
  newChatIn: (p: string) => `Новый чат: ${p}`,
  newChatSame: 'Новый чат в том же проекте',
  search: 'Найти в разговорах…',
  searchLabel: 'Найти в разговорах',
  filter: 'Фильтр по проекту',
  allProjects: 'Все проекты',
  noProject: 'Без проекта',
  pinned: 'Закреплённые',
  pinnedMark: 'Закреплён: ',
  needsDecision: 'Нужно решение',
  archive: (n: number | null) => (n === null ? 'Архив' : `Архив (${n})`),
  archiveTitle: 'Архив',
  allThreads: 'Все разговоры',
  nothingFound: (q: string) => `По «${q}» разговоров нет. Ищу в названиях и тексте.`,
  archiveEmpty: 'Архив пуст.',
  empty: 'Здесь пока нет разговоров.',
  telegram: 'Telegram',
  telegramHint: 'Разговор из Telegram: один на день',
  actions: (title: string) => `Действия с разговором «${title}»`,
  actionsHead: 'Действия с разговором',
  rename: 'Переименовать',
  renameLabel: 'Новое название разговора',
  move: 'Переместить в проект…',
  moveTitle: 'Переместить в проект',
  current: 'сейчас',
  pin: 'Закрепить',
  unpin: 'Открепить',
  toArchive: 'В архив',
  unarchive: 'Вернуть из архива',
  remove: 'Удалить',
  removeHint: 'можно отменить',
  inArchive: 'в архиве',
  chipTitle: 'Проект разговора: от него зависят файлы и разрешения',
  chipMenu: 'Проект разговора',
  renamed: 'Переименован',
  moved: (p: string | null) => (p ? `Перемещён в «${p}»` : 'Теперь без проекта'),
  pinnedToast: (t: string) => `Закреплён: «${t}»`,
  unpinnedToast: 'Откреплён',
  archived: (t: string) => `В архиве: «${t}»`,
  unarchived: (t: string) => `Вернул из архива: «${t}»`,
  deleted: 'Удалено',
  undo: 'Отменить',
  openArchive: 'Архив',
  newIn: (p: string | null) => (p ? `Новый разговор в проекте «${p}»` : 'Новый разговор'),
  newInLead: (p: string | null) =>
    p ? 'Помощник видит файлы, дела и прошлые разговоры этого проекта.' : 'Без проекта: помощник видит вашу память, но не файлы проектов. Проект можно выбрать в шапке.',
  // project page «Разговоры»
  tabChats: 'Разговоры',
  tabAbout: 'О проекте',
  colThread: 'Разговор',
  colLast: 'Последнее сообщение',
  colModel: 'Модель',
  colActions: 'Действия',
  projectEmpty: 'В проекте пока нет разговоров',
  projectEmptyLead: (p: string) => `Новый чат отсюда сразу попадёт в «${p}»: помощник будет видеть его файлы и дела.`,
  count: (n: number) => `${n} ${plural(n, 'разговор', 'разговора', 'разговоров')}`,
  paletteNewIn: (p: string) => `Новый чат в проекте «${p}»`,
  paletteArchive: 'Архив разговоров',
}
