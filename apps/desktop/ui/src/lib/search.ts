// Document search and the file index (spec: desktop-search; daemon API `/v1/search`,
// `/v1/index`; wire types: lh-proto `files`).

import { plural } from '@/strings'

export interface SearchHit {
  /** Machine locator: `Лист1!B12`, `slide 3`, `page 2`. */
  locator: string
  /** `Лист1!B12`, `слайд 3 › «Итоги»`, `стр. 2`. */
  label: string
  /** `Бюджет.xlsx, Лист1!B12`. */
  cite: string
  snippet: string
  /** UTF-16 `[start, end)` ranges of matched words in `snippet`. */
  highlights: [number, number][]
  score: number
}

export interface SearchGroup {
  path: string
  name: string
  kind: string
  format: string
  projects: string[]
  modified: string
  hits: SearchHit[]
}

export interface SearchResponse {
  query: string
  groups: SearchGroup[]
  took_ms: number
  indexing: boolean
}

/** One found thing of the unified search (`search_all`, lh-proto `search`). */
export interface SearchAllItem {
  /** `person`, `fact`, `thread`, `task`, `project`, `goal`, `workspace`, `document`. */
  kind: string
  id: string
  title: string
  subtitle?: string | null
  private?: boolean
}

export interface SearchAllGroup {
  id: string
  title: string
  items: SearchAllItem[]
  total: number
}

export interface SearchAll {
  query: string
  groups: SearchAllGroup[]
}

export interface IndexRoot {
  path: string
  source: 'settings' | 'project'
  project_id?: string
  project_name?: string
  exists: boolean
  files: number
  errors: number
}

export interface IndexStatus {
  enabled: boolean
  state: 'idle' | 'indexing' | 'off' | 'error'
  progress?: { phase: string; done: number; total: number; current?: string }
  files: number
  chunks: number
  errors: number
  bytes: number
  watching: boolean
  last?: { seen: number; indexed: number; unchanged: number; removed: number; errors: number; millis: number; cancelled: boolean; finished_at: string }
  roots: IndexRoot[]
  recent_errors: { path: string; error: string }[]
  message?: string
}

declare module '@/lib/api' {
  interface Commands {
    search_query: [{ query: string; project?: string | null; kinds?: string[] }, SearchResponse]
    search_all: [{ query: string; limit?: number }, SearchAll]
    index_status: [undefined, IndexStatus]
    index_add_root: [{ path: string }, IndexStatus]
    index_remove_root: [{ path: string }, IndexStatus]
    index_rebuild: [undefined, IndexStatus]
    search_open: [{ path: string; reveal: boolean }, { path: string }]
  }
}

/** Kinds offered as filters, in order. */
export const KINDS = ['spreadsheet', 'document', 'presentation', 'pdf', 'text'] as const
export type Kind = (typeof KINDS)[number]

/** Split a snippet into plain and highlighted parts (UTF-16 ranges, as JavaScript indexes). */
export function marked(snippet: string, ranges: [number, number][]): { text: string; hit: boolean }[] {
  const out: { text: string; hit: boolean }[] = []
  let at = 0
  for (const [a, b] of [...ranges].sort((x, y) => x[0] - y[0])) {
    if (a < at || b > snippet.length || a >= b) continue
    if (a > at) out.push({ text: snippet.slice(at, a), hit: false })
    out.push({ text: snippet.slice(a, b), hit: true })
    at = b
  }
  if (at < snippet.length) out.push({ text: snippet.slice(at), hit: false })
  return out
}

/** The folder of a path, with the home folder as `~`. */
export function folderOf(path: string): string {
  const dir = path.replace(/\/[^/]*$/, '')
  return dir.replace(/^\/Users\/[^/]+/, '~').replace(/^\/home\/[^/]+/, '~')
}

const bytes = (n: number) =>
  n >= 1024 * 1024 ? `${(n / 1024 / 1024).toLocaleString('ru-RU', { maximumFractionDigits: 1 })} МБ` : `${Math.ceil(n / 1024)} КБ`

/** Texts of the Search screen. */
export const sr = {
  nav: 'Поиск',
  paletteItem: (q: string) => `Искать «${q}» в документах`,
  title: 'Поиск по документам',
  lead: 'Таблицы, документы, презентации, PDF и заметки из ваших проектов и выбранных папок.',
  label: 'Что найти',
  placeholder: 'Например: итоговый бюджет',
  submit: 'Найти',
  kindsLabel: 'Тип файлов',
  allKinds: 'Все',
  kind: (k: string) =>
    ({ spreadsheet: 'Таблицы', document: 'Документы', presentation: 'Презентации', pdf: 'PDF', text: 'Текст' })[k] ?? k,
  projectLabel: 'Проект',
  allProjects: 'Все проекты',
  found: (files: number, ms: number) =>
    `Найдено в ${files} ${plural(files, 'файле', 'файлах', 'файлах')} · ${ms} мс`,
  nothing: 'Ничего не нашлось. Попробуйте другие слова или уберите фильтры.',
  indexing: 'Индекс ещё строится — результаты могут быть неполными.',
  hint: 'Введите слова — найду места в файлах с точным адресом: ячейка, слайд, страница.',
  emptyIndex:
    'В индексе пока нет файлов. Папки проектов добавляются сами; другую папку можно добавить в расширенном режиме.',
  inIndex: (files: number, roots: number) =>
    `В индексе ${files} ${plural(files, 'файл', 'файла', 'файлов')} из ${roots} ${plural(roots, 'папки', 'папок', 'папок')}.`,
  open: 'Открыть',
  openFile: (name: string) => `Открыть «${name}»`,
  reveal: 'Показать в Finder',
  revealFile: (name: string) => `Показать «${name}» в Finder`,
  copy: 'Скопировать ссылку',
  copied: 'Ссылка скопирована',
  results: 'Результаты поиска',
  more: (n: number) => `ещё ${n}`,
  // Extended: index status
  indexTitle: 'Индекс',
  state: (s: IndexStatus) =>
    s.state === 'indexing'
      ? s.progress && s.progress.total
        ? `Индексирую: ${s.progress.done} из ${s.progress.total}`
        : 'Индексирую…'
      : s.state === 'off'
        ? 'Выключен в настройках'
        : s.state === 'error'
          ? `Недоступен${s.message ? `: ${s.message}` : ''}`
          : 'Готов',
  stats: (s: IndexStatus) =>
    `${s.files} ${plural(s.files, 'файл', 'файла', 'файлов')} · ${s.chunks} ${plural(s.chunks, 'фрагмент', 'фрагмента', 'фрагментов')} · ${bytes(s.bytes)}${s.watching ? ' · следит за изменениями' : ''}`,
  roots: 'Папки',
  fromProject: (n?: string) => `проект${n ? ` «${n}»` : ''}`,
  fromSettings: 'добавлена вручную',
  noFolder: 'папки нет',
  files: (n: number) => `${n} ${plural(n, 'файл', 'файла', 'файлов')}`,
  removeRoot: (p: string) => `Не индексировать ${p}`,
  addRoot: 'Добавить папку',
  addRootLabel: 'Путь к папке',
  addRootPh: '~/Documents',
  add: 'Добавить',
  rebuild: 'Перестроить',
  rebuilding: 'Перестраиваю…',
  errors: 'Не удалось прочитать',
}
