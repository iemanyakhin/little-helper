// Weekly review (spec: weekly-review; daemon API `/v1/reviews*`). Steps, entries, proposals and
// dates are computed by the daemon's code; the screen shows them and sends the user's choices.

import type { SettingsView } from '@/lib/api'
import { plural } from '@/strings'

export interface ReviewProposal {
  id: string
  /** `complete`, `defer`, `drop`, `next_action`. */
  kind: string
  label: string
  /** A `defer` proposal's date (`YYYY-MM-DD`). */
  date?: string
  needs_title?: boolean
  /** `pending`, `accepted`, `skipped`, `failed`. */
  status: string
  result?: string
  error?: string
}

export interface ReviewEntry {
  /** `inbox`, `item`, `project`, `event`, `goal`. */
  kind: string
  id: string
  title: string
  detail?: string
  proposals?: ReviewProposal[]
}

export interface ReviewStep {
  id: string
  title: string
  question: string
  note?: string
  entries: ReviewEntry[]
  done: boolean
}

export interface ReviewOutcome {
  accepted: number
  skipped: number
  failed: number
  completed: number
  deferred: number
  dropped: number
  next_actions: number
}

export interface Review {
  id: string
  /** `open`, `done`, `abandoned`. */
  status: string
  trigger: string
  created_at: string
  updated_at: string
  completed_at?: string
  as_of: string
  tone: string
  intro: string
  source: string
  model?: string
  fallback?: string
  steps: ReviewStep[]
  outcome: ReviewOutcome
}

declare module '@/lib/api' {
  interface Commands {
    review_current: [undefined, Review | null]
    review_start: [{ fresh: boolean }, Review]
    review_get: [{ id: string }, Review]
    reviews_list: [undefined, { reviews: Review[] }]
    review_accept: [{ id: string; proposal: string; title: string | null; date: string | null }, Review]
    review_skip: [{ id: string; proposal: string }, Review]
    review_step_done: [{ id: string; step: string }, Review]
    review_complete: [{ id: string }, Review]
  }
}

/** Is the weekly review on (module and its part `weekly_review`). */
export const reviewOn = (s: SettingsView) => {
  const p = (s.values?.modules as { productivity?: { enabled?: boolean; weekly_review?: boolean } } | undefined)?.productivity
  return Boolean(p?.enabled) && p?.weekly_review !== false
}

/** Pending proposals of a step. */
export const pendingIn = (s: ReviewStep) =>
  s.entries.reduce((n, e) => n + (e.proposals ?? []).filter((p) => p.status === 'pending').length, 0)

export const rv = {
  title: 'Итоги недели',
  nav: 'Итоги недели',
  lead: 'Пройдите шаги по порядку. Предложения посчитал код по вашим спискам; ничего не меняется, пока вы не примете.',
  start: 'Начать обзор',
  starting: 'Готовлю обзор…',
  restart: 'Начать заново',
  keep: 'Продолжить',
  continued: (day: string) =>
    `Этот обзор начат ${day}: списки в нём на тот день. Продолжить его или начать заново со свежими данными? Начатый обзор тогда закроется.`,
  noneOpen: 'Открытого обзора нет. Обзор собирает входящие, действия, ожидание, проекты, «когда-нибудь», календарь следующей недели и цели.',
  stepOf: (i: number, n: number) => `Шаг ${i} из ${n}`,
  steps: 'Шаги обзора',
  empty: 'Здесь пусто — можно идти дальше.',
  stepDone: 'Шаг пройден',
  stepDoneMark: '✓ пройден',
  next: 'Дальше',
  prev: 'Назад',
  finish: 'Завершить обзор',
  finished: 'Обзор завершён',
  accept: 'Принять',
  skip: 'Пропустить',
  titleLabel: 'Следующее действие',
  titlePh: 'Что сделать первым',
  dateLabel: 'Новая дата',
  deferTo: (d: string) => `Перенести на ${d}`,
  status: (s: string) =>
    ({ accepted: '✓ принято', skipped: 'пропущено', failed: 'не получилось' })[s] ?? s,
  pending: (n: number) => (n ? `${n} ${plural(n, 'предложение', 'предложения', 'предложений')}` : 'без предложений'),
  outcome: (o: ReviewOutcome) =>
    [
      o.completed ? `закрыто ${o.completed}` : '',
      o.deferred ? `перенесено ${o.deferred}` : '',
      o.dropped ? `снято ${o.dropped}` : '',
      o.next_actions ? `новых действий ${o.next_actions}` : '',
      o.skipped ? `пропущено ${o.skipped}` : '',
    ]
      .filter(Boolean)
      .join(' · ') || 'без изменений',
  source: (r: Review) => (r.source === 'model' ? `текст: ${r.model ?? 'модель'}` : 'текст: шаблон, без модели'),
  ready: 'Пора еженедельного обзора',
  open: 'Открыть',
  past: 'Прошлые обзоры',
}

/** The local day (`YYYY-MM-DD`) of an RFC 3339 time with its offset, as the daemon wrote it. */
export function localDay(stamp: string): string {
  return stamp.slice(0, 10)
}

/** An open review prepared on an earlier day than `today` (`YYYY-MM-DD`) has old lists. */
export function startedEarlier(r: Review, today: string): boolean {
  return r.status === 'open' && localDay(r.as_of) < today
}

/** `2026-12-02…` → «2 декабря». */
export function dayMonth(stamp: string): string {
  const [y, m, d] = localDay(stamp).split('-').map(Number)
  if (!y || !m || !d) return stamp
  return new Date(y, m - 1, d).toLocaleDateString('ru-RU', { day: 'numeric', month: 'long' })
}
