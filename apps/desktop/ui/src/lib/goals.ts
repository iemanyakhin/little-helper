// Goals (spec: desktop-goals; daemon API: goals). Progress, schedule, trend and dates come
// from the daemon (computed by code); here they are only shown.

import type { Project, SettingsView, SuggestedDate, TaskItem } from '@/lib/api'
import { plural } from '@/strings'

export interface IfThen {
  if: string
  then: string
}

export interface Goal {
  id: string
  title: string
  level: string
  area: string
  framework: string
  why?: string
  status: string
  start_date: string
  target?: SuggestedDate
  project_ids: string[]
  next_action_id?: string
  if_then: IfThen[]
  review_rrule?: string
  created_at: string
  updated_at: string
}

export interface KeyResultProgress {
  id: string
  goal_id: string
  kind: 'metric' | 'milestone' | string
  title: string
  unit?: string
  start?: number
  target?: number
  current?: number
  done: boolean
  fraction?: number
  percent?: number
  trend?: string
  history: number[]
}

export interface GoalProgress {
  percent?: number
  source: string
  expected_percent?: number
  /** `on_track`, `behind`, `no_target`, `none`. */
  schedule: string
  trend?: string
  stalled: boolean
  last_movement: string
  days_without_movement: number
  needs_next_action: boolean
  actions_done: number
  actions_total: number
  review_rrule: string
  next_reflection?: string
  reflection_due: boolean
}

export interface CheckIn {
  id: string
  kr_id?: string
  value?: number
  done?: boolean
  date: string
  note?: string
  created_at: string
}

export interface ProposedKeyResult {
  title: string
  kind: string
  unit?: string
  start?: number
  target?: number
}

export interface Proposal {
  refined_title?: string
  alternatives: string[]
  deadline_phrase?: string
  target?: SuggestedDate
  key_results: ProposedKeyResult[]
  obstacles: string[]
  if_then: IfThen[]
  checks: { id: string; ok: boolean; note?: string }[]
  next_action?: { title: string; context?: string; estimate_min?: number; due_phrase?: string; due?: SuggestedDate }
  questions: string[]
}

export interface Analysis {
  id: string
  goal_id: string
  status: 'pending' | 'accepted' | 'rejected' | string
  model: string
  proposal: Proposal
  warnings?: string[]
  created_at: string
}

export interface Reflection {
  id: string
  date: string
  kind: string
  answers: { question: string; answer: string }[]
  summary?: string
  model?: string
  warnings?: string[]
  created_at: string
}

export interface GoalSummary {
  goal: Goal
  framework_title: string
  progress: GoalProgress
  key_results: KeyResultProgress[]
  next_action?: TaskItem
}

export interface GoalDetail extends GoalSummary {
  projects: Project[]
  checkins: CheckIn[]
  analyses: Analysis[]
  reflections: Reflection[]
  reflection_questions: string[]
}

export interface NewKeyResult {
  title: string
  kind?: string
  unit?: string
  start?: number
  target?: number
}

export interface NewGoal {
  title: string
  framework?: string
  level?: string
  area?: string
  why?: string
  target?: string
  key_results?: NewKeyResult[]
}

export interface NewCheckIn {
  kr?: string
  value?: number
  done?: boolean
  date?: string
  note?: string
}

declare module '@/lib/api' {
  interface Commands {
    goals_list: [{ status: string }, { goals: GoalSummary[] }]
    goal_get: [{ id: string }, GoalDetail]
    goal_create: [{ goal: NewGoal }, GoalDetail]
    goal_checkin: [{ id: string; checkin: NewCheckIn }, { checkin: CheckIn; detail: GoalDetail }]
    goal_analyze: [{ id: string }, Analysis]
    goal_accept: [
      { id: string; analysis: string | null; accept: { use_refined_title?: boolean; skip_next_action?: boolean } | null },
      GoalDetail,
    ]
    goal_reject: [{ id: string; analysis: string | null }, GoalDetail]
    goal_reflect: [
      { id: string; reflection: { answers: { question: string; answer: string }[]; summarize?: boolean } },
      { reflection: Reflection; detail: GoalDetail },
    ]
  }
}

/** Is the part `goals` of the productivity module on (the screen exists only then). */
export const goalsOn = (s: SettingsView) => {
  const p = (s.values?.modules as { productivity?: { enabled?: boolean; goals?: boolean } } | undefined)?.productivity
  return Boolean(p?.enabled) && p?.goals !== false
}

/** Display names of the frameworks (trademark rule: WOOP® with ®). */
export const FRAMEWORKS: [string, string][] = [
  ['project_planning', 'Планирование проекта'],
  ['smart', 'SMART'],
  ['okr', 'OKR'],
  ['woop', 'WOOP®'],
  ['twelve_week', '12-недельный год'],
]

export const g = {
  tabOverview: 'Обзор',
  title: 'Цели',
  lead: (n: number, active: number, paused: number) =>
    n
      ? `${n} ${plural(n, 'цель', 'цели', 'целей')} · ${active} ${plural(active, 'активна', 'активны', 'активны')}` +
        (paused ? `, ${paused} на паузе` : '')
      : 'Пока нет целей',
  trendArrow: (t?: string) => (t === 'up' ? '↑' : t === 'down' ? '↓' : t === 'flat' ? '→' : null),
  empty: 'Целей пока нет. Добавьте первую: формулировку, фреймворк и срок — прогресс посчитает код.',
  add: 'Новая цель',
  addTitle: 'Формулировка',
  addTitlePh: 'Пробежать полумарафон к маю',
  addFramework: 'Фреймворк',
  addTarget: 'Срок',
  addTargetPh: 'к маю, 2027-05-01',
  addMetric: 'Показатель (необязательно)',
  addMetricPh: 'Длинная пробежка',
  addTargetValue: 'Цель',
  addUnit: 'Ед.',
  create: 'Создать',
  cancel: 'Отмена',
  back: 'Цели',
  level: (l: string) => ({ life: 'Жизненная', year: 'На год', quarter: 'На квартал', project: 'Проектная' })[l] ?? l,
  area: (a: string) => (a === 'work' ? 'работа' : 'личная'),
  status: (p: GoalProgress, status: string): [string, 'success' | 'warning' | 'neutral' | 'info'] => {
    if (status === 'paused') return ['Пауза', 'neutral']
    if (status === 'done') return ['Достигнута', 'success']
    if (status === 'dropped') return ['Снята', 'neutral']
    if (p.schedule === 'behind') return ['Отстаёт', 'warning']
    if (p.schedule === 'on_track') return ['В графике', 'success']
    return ['Без срока', 'info']
  },
  trend: (t?: string) => (t === 'up' ? '↑ растёт' : t === 'down' ? '↓ снижается' : t === 'flat' ? '→ без изменений' : null),
  plan: (e: number) => `план ${e}%`,
  next: 'Следующий шаг:',
  noNext: 'Нет следующего действия — цель не двигается',
  stalled: (d: number) => `Без движения ${d} ${plural(d, 'день', 'дня', 'дней')}`,
  reflection: 'Рефлексия:',
  reflectionDue: 'пора',
  framework: (f: string) => `фреймворк ${f}`,
  until: (d: string) => `до ${d}`,
  progressOf: (title: string, p: number) => `${title}: ${p}%`,
  // goal page
  analysis: 'Анализ',
  analyze: 'Разобрать цель',
  analyzing: 'Модель разбирает цель…',
  analysisLead: 'Модель предлагает формулировку, ключевые результаты и первый шаг; даты и проценты считает код. Ничего не меняется, пока вы не примете.',
  proposal: 'Предложение',
  refined: 'Формулировка:',
  or: 'или',
  deadline: 'Срок:',
  krs: 'Ключевые результаты:',
  obstacles: 'Препятствия:',
  ifThen: (p: IfThen) => `Если ${p.if} — то ${p.then}`,
  nextAction: 'Первый шаг:',
  questions: 'Вопросы:',
  warning: 'Внимание:',
  accept: 'Принять',
  acceptRefined: 'Принять с новой формулировкой',
  reject: 'Отклонить',
  accepted: 'Предложение принято',
  rejected: 'Предложение отклонено',
  steps: 'Следующие шаги',
  noSteps: 'Следующего действия нет. Разберите цель или добавьте действие в «Действиях».',
  progress: 'Прогресс',
  noKrs: 'Ключевых результатов нет: прогресс считается по выполненным действиям связанных проектов.',
  checkin: 'Отметить',
  checkinValue: (k: string) => `Новое значение: ${k}`,
  checkinDone: 'Готово',
  checkinSaved: 'Отмечено',
  checkinNote: 'Заметка',
  history: (n: number) => `последние ${n} ${plural(n, 'отметка', 'отметки', 'отметок')}`,
  reflectionTitle: 'Рефлексия',
  reflect: 'Провести рефлексию',
  reflectSave: 'Сохранить рефлексию',
  reflectSaved: 'Рефлексия сохранена',
  nextReflection: (d: string, due: boolean) => (due ? `рефлексия пора (с ${d})` : `следующая — ${d}`),
  noReflections: 'Рефлексий ещё не было.',
  noSummary: '(без резюме)',
  why: 'Зачем:',
  plans: 'Планы «если — то»',
  value: (v?: number) => (v == null ? '—' : v.toLocaleString('ru-RU', { maximumFractionDigits: 2 })),
}

/** `2027-05-01` → `1 мая 2027` (dates are computed by the daemon; this only formats them). */
export function dayText(iso?: string | null): string {
  if (!iso) return '—'
  const [y, m, d] = iso.slice(0, 10).split('-').map(Number)
  if (!y || !m || !d) return iso
  return new Date(y, m - 1, d).toLocaleDateString('ru-RU', { day: 'numeric', month: 'long', year: 'numeric' })
}

/** `пт, 4 дек` for a short date. */
export function shortDay(iso?: string | null): string {
  if (!iso) return '—'
  const [y, m, d] = iso.slice(0, 10).split('-').map(Number)
  if (!y || !m || !d) return iso
  return new Date(y, m - 1, d).toLocaleDateString('ru-RU', { weekday: 'short', day: 'numeric', month: 'short' })
}

export function krValue(k: KeyResultProgress): string {
  if (k.kind !== 'metric') return k.done ? 'готово' : 'не готово'
  const u = k.unit ? ` ${k.unit}` : ''
  return `${g.value(k.current)} / ${g.value(k.target)}${u}`
}
