// The plan of a project or a goal (change add-gantt) and the flows of a period (change
// add-reflection-sankey). Dates, lags, loads and flows come from the daemon (computed by code);
// the screens only draw them. A drag turns into new dates here (whole days from the pointer),
// which the daemon checks and stores with an «Отменить» entry.

import type { TaskItem } from '@/lib/api'
import { plural } from '@/strings'

export interface PlanBar {
  id: string
  kind: 'task' | 'goal' | string
  title: string
  section: string
  project_id?: string
  start: string
  end: string
  start_from: 'planned' | 'defer' | 'today' | 'done' | 'goal' | string
  status: 'done' | 'active' | 'waiting' | 'overdue' | 'planned' | string
  estimate_min?: number
  due?: string
  lag_days: number
  blocked_by?: string[]
  blocked: boolean
  warnings?: string[]
  critical: boolean
  editable: boolean
}

export interface PlanMilestone {
  id: string
  kind: 'milestone' | 'key_result' | 'goal_target' | 'meeting' | string
  title: string
  date: string
  done: boolean
  editable: boolean
  owner_id?: string
  time?: string
}

export interface PlanLink {
  from: string
  to: string
  status: 'confirmed' | 'proposed' | string
  reason?: string
}

export interface WeekLoad {
  start: string
  end: string
  hours: number
  plan_hours: number
  meeting_hours: number
  capacity_h: number
  over: boolean
}

export interface PlanView {
  scope: string
  id: string
  title: string
  today: string
  from: string
  to: string
  bars: PlanBar[]
  milestones: PlanMilestone[]
  links: PlanLink[]
  weeks: WeekLoad[]
  capacity_h: number
  critical: string[]
  projects: { id: string; outcome: string }[]
  calendar_stale?: boolean
}

export interface PlanChanged {
  summary: string
  undo_id?: string
  task?: TaskItem
  warnings?: string[]
}

export interface FlowNode {
  id: string
  kind: 'period' | 'area' | 'project' | 'activity' | 'goal' | string
  label: string
  value: number
}

export interface FlowLink {
  source: string
  target: string
  value: number
}

export interface Flows {
  period: string
  from: string
  to: string
  label: string
  measure: 'hours' | 'count' | string
  view: 'activity' | 'goal' | string
  nodes: FlowNode[]
  links: FlowLink[]
  totals: { kind: string; label: string; count: number; hours: number }[]
  total: number
}

export interface UnassignedMeeting {
  key: string
  title: string
  date: string
  minutes: number
  attendees: number
  suggestions: string[]
}

export interface FlowsView {
  current: Flows
  previous?: Flows
  unassigned: UnassignedMeeting[]
  projects: { key: string; name: string }[]
  calendar_stale?: boolean
}

export interface FlowQuery {
  period: string
  date?: string
  from?: string
  to?: string
  measure: string
  view: string
  compare: boolean
  goal?: string
}

export type PlanScope = 'workspace' | 'project' | 'goal'
export type Zoom = 'week' | 'month' | 'quarter'

declare module '@/lib/api' {
  interface Commands {
    plan_get: [{ scope: PlanScope; id: string }, PlanView]
    plan_task_change: [{ id: string; change: { planned_start?: string; due?: string } }, PlanChanged]
    plan_link: [
      { action: 'add' | 'remove' | 'confirm' | 'reject' | 'propose'; taskId: string; blockedBy: string; reason?: string | null },
      unknown,
    ]
    plan_milestone_add: [{ milestone: { project_id: string; title: string; date: string } }, PlanMilestone]
    plan_milestone_change: [{ id: string; patch: { title?: string; date?: string; done?: boolean } }, PlanChanged]
    plan_milestone_delete: [{ id: string }, PlanChanged]
    plan_kr_date: [{ id: string; dueDate: string }, PlanChanged]
    flows_get: [{ query: FlowQuery }, FlowsView]
    flows_observe: [{ query: FlowQuery }, { text: string; source: string; fallback?: string }]
    flow_rules: [undefined, { rules: { id: string; kind: string; value: string; project: string }[] }]
    flow_rule_add: [{ rule: { kind: string; value: string; project: string } }, { id: string }]
    flow_rule_delete: [{ id: string }, null]
  }
}

// ---------------------------------------------------------------- dates (whole days, UTC math)

const DAY = 86_400_000

export function toMs(d: string): number {
  return Date.UTC(Number(d.slice(0, 4)), Number(d.slice(5, 7)) - 1, Number(d.slice(8, 10)))
}

export function fromMs(ms: number): string {
  return new Date(ms).toISOString().slice(0, 10)
}

export function addDays(d: string, n: number): string {
  return fromMs(toMs(d) + n * DAY)
}

export function daysBetween(a: string, b: string): number {
  return Math.round((toMs(b) - toMs(a)) / DAY)
}

const MON = ['янв', 'фев', 'мар', 'апр', 'мая', 'июн', 'июл', 'авг', 'сен', 'окт', 'ноя', 'дек']

/** «8 дек». */
export function dayLabel(d: string): string {
  return `${Number(d.slice(8, 10))} ${MON[Number(d.slice(5, 7)) - 1]}`
}

/** Pixels per day of a zoom level. */
export const DAY_PX: Record<Zoom, number> = { week: 44, month: 16, quarter: 6 }

/** What a drag does: the whole bar moves start and due together; the right edge moves only due. */
export function dragChange(bar: PlanBar, mode: 'move' | 'resize', days: number): { planned_start?: string; due?: string } | null {
  if (!days) return null
  if (mode === 'move') {
    const change: { planned_start?: string; due?: string } = { planned_start: addDays(bar.start, days) }
    // the due date keeps its distance from the start; an item without one gets none
    if (bar.due) change.due = addDays(bar.due, days)
    return change
  }
  const end = addDays(bar.due ?? bar.end, days)
  if (end < bar.start) return null
  return { due: end }
}

// ---------------------------------------------------------------- strings

const hours = (h: number) => `${Number.isInteger(h) ? h : h.toFixed(1)} ч`

export const pl = {
  tab: 'План',
  title: 'План',
  zoom: 'Масштаб',
  zoomWeek: 'Неделя',
  zoomMonth: 'Месяц',
  zoomQuarter: 'Квартал',
  viewChart: 'Диаграмма',
  viewTable: 'Таблица',
  view: 'Вид',
  today: 'Сегодня',
  critical: 'Критическая цепочка',
  criticalHint: 'Самая длинная цепочка зависимых задач: сдвиг любой из них сдвигает конец.',
  empty: 'Здесь пока нечего показать: добавьте задачи с оценкой или сроком, вехи или ключевые результаты.',
  stale: 'Календарь сейчас не читается — встречи могут быть не все.',
  chartLabel: (title: string) => `План «${title}»`,
  keysHint: '← → — сдвинуть на день · Shift + ← → — изменить срок · Enter — подробнее',
  barLabel: (b: PlanBar) =>
    `${b.title}: ${dayLabel(b.start)} – ${dayLabel(b.end)}${b.due ? `, срок ${dayLabel(b.due)}` : ''}` +
    `${b.lag_days > 0 ? `, отставание ${b.lag_days} ${plural(b.lag_days, 'день', 'дня', 'дней')}` : ''}` +
    `${b.blocked ? ', ждёт другую задачу' : ''}${b.critical ? ', на критической цепочке' : ''}`,
  status: (s: string) =>
    ({ done: 'сделано', active: 'в работе', waiting: 'ждёт', overdue: 'просрочено', planned: 'запланировано' })[s] ?? s,
  milestoneKind: (k: string) =>
    ({ milestone: 'Веха', key_result: 'Ключевой результат', goal_target: 'Срок цели', meeting: 'Встреча' })[k] ?? k,
  milestoneLabel: (m: PlanMilestone) => `${pl.milestoneKind(m.kind)}: ${m.title}, ${dayLabel(m.date)}${m.time ? ` ${m.time}` : ''}${m.done ? ', готово' : ''}`,
  lag: (n: number) => `+${n} ${plural(n, 'день', 'дня', 'дней')}`,
  warning: (w: string) =>
    ({
      blocked: 'Ждёт задачу, которая ещё не сделана',
      starts_before_blocker: 'Начинается раньше, чем закончится задача, которую ждёт',
      late: 'Заканчивается позже срока',
    })[w] ?? w,
  overload: (w: WeekLoad) => `Неделя ${dayLabel(w.start)}: ${hours(w.hours)} задач при ёмкости ${hours(w.capacity_h)}`,
  weekLoad: (w: WeekLoad) =>
    `${dayLabel(w.start)} – ${dayLabel(w.end)}: ${hours(w.hours)} из ${hours(w.capacity_h)}` +
    (w.meeting_hours ? `, встречи ${hours(w.meeting_hours)}` : '') +
    (w.over ? ' — перегруз' : ''),
  loadTitle: 'Нагрузка по неделям',
  loadLead: 'Оценки открытых задач всех проектов против ёмкости недели из настроек целей.',
  // table
  colTask: 'Задача',
  colStart: 'Начало',
  colEnd: 'Конец',
  colDue: 'Срок',
  colStatus: 'Статус',
  colLag: 'Отставание',
  colWaits: 'Ждёт',
  start: (b: PlanBar) => `Начало «${b.title}»`,
  due: (b: PlanBar) => `Срок «${b.title}»`,
  // dependencies
  links: 'Зависимости',
  linksLead: 'Задача начинается после той, которую ждёт. Связи от помощника — пунктиром, пока вы их не подтвердите.',
  addLink: 'Добавить зависимость',
  waits: 'ждёт',
  linkWho: 'Задача',
  linkWhat: 'ждёт задачу',
  link: 'Связать',
  unlink: (a: string, b: string) => `Убрать: «${a}» ждёт «${b}»`,
  proposed: 'Предложено помощником',
  confirm: 'Подтвердить',
  reject: 'Отклонить',
  linkText: (a: string, b: string) => `«${a}» ждёт «${b}»`,
  cycle: 'Так получится замкнутый круг зависимостей — связь не добавлена.',
  // milestones
  milestones: 'Вехи',
  addMilestone: 'Добавить веху',
  milestoneTitle: 'Название вехи',
  milestoneDate: 'Дата вехи',
  milestoneProject: 'Результат',
  add: 'Добавить',
  undo: 'Отменить',
  done: 'Сделано',
  doneTitle: (s: string) => `Сделано · ${s}`,
  undone: 'Отменено',
}

export const fl = {
  title: 'Куда ушло время',
  lead: 'Потоки посчитаны по задачам, встречам, разговорам, отметкам целей и контактам — имена людей не показываются.',
  goalTitle: 'Куда шло время',
  goalLead: 'Поток в эту цель против остального за период.',
  period: 'Период',
  periods: { week: 'Неделя', month: 'Месяц', quarter: 'Квартал', cycle: '12 недель', custom: 'Свой' } as Record<string, string>,
  measure: 'Мера',
  hours: 'Часы',
  count: 'Количество',
  viewLabel: 'Поток',
  viewActivity: 'По видам',
  viewGoal: 'По целям',
  compare: 'Сравнить с прошлым',
  from: 'С',
  to: 'По',
  chart: (label: string) => `Потоки за ${label}`,
  table: 'Потоки таблицей',
  showTable: 'Таблица',
  showChart: 'Диаграмма',
  colFrom: 'Откуда',
  colTo: 'Куда',
  colValue: 'Сколько',
  empty: 'За этот период нет отмеченных активностей.',
  total: (v: number, m: string) => `Всего: ${fl.value(v, m)}`,
  value: (v: number, m: string) => (m === 'hours' ? hours(v) : `${Number.isInteger(v) ? v : v.toFixed(1)}`),
  hoursNote: 'В часах — встречи и задачи (по оценке, без оценки — 30 мин). Разговоры, отметки и контакты — в количестве.',
  previous: (label: string) => `Было: ${label}`,
  unassigned: 'Встречи без проекта',
  unassignedLead: 'Привяжите встречу к проекту — правило запомнится для таких же встреч.',
  bind: 'Привязать',
  bindTo: (title: string) => `Проект для «${title}»`,
  bindBy: 'Запомнить по',
  byTitle: 'названию',
  byKeyword: 'слову',
  bound: (title: string) => `«${title}» привязана — правило запомнено`,
  minutes: (m: number) => `${m} мин`,
  attendees: (n: number) => `${n} ${plural(n, 'участник', 'участника', 'участников')}`,
  observe: 'Наблюдения',
  observing: 'Смотрю…',
  observeTemplate: 'Простой текст: модель недоступна или назвала числа, которых нет в данных.',
  noProductivity: 'Включите модуль «Продуктивность», чтобы видеть потоки.',
}
