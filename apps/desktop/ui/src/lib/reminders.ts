// Reminders (spec: reminders; daemon API `/v1/reminders*`, `/v1/goals/{id}/nudges`) and the
// settings sections that change how they go out. Moments are computed by the daemon's code;
// here they are only formatted.

import type { SettingsView } from '@/lib/api'

export interface ReminderDelivery {
  channel: string
  status: string
  error?: string
}

export interface Reminder {
  id: string
  /** `explicit`, `action`, `waiting`, `goal`. */
  kind: string
  text: string
  source_id?: string
  /** RFC 3339 with the user's offset. */
  due: string
  when_text?: string
  /** `scheduled`, `held`, `delivered`, `folded`, `briefed`, `cancelled`. */
  status: string
  reason?: string
  held_until?: string
  late?: boolean
  created_at: string
  delivered_at?: string
  deliveries?: ReminderDelivery[]
}

/** A goal's own reminder settings; an absent field means «as in settings». */
export interface GoalNudges {
  tone?: string
  frequency?: string
  channels?: string[]
}

export interface TelegramStatus {
  enabled: boolean
  token_set: boolean
  bot: { id: number; username: string } | null
  bot_error: string | null
  paired: boolean
  owner: { chat_id: number; name: string; paired_at: string } | null
  pairing_pending: boolean
  polling: boolean
  last_error: string | null
}

export interface TelegramPairing {
  code: string
  expires_at: string
  bot_username: string | null
}

export interface BackupStatus {
  dir: string
  initialized: boolean
  last_commit: { id: string; message: string; time: string } | null
  pending: boolean
  commit_in_s: number | null
  remote: string | null
  unpushed: number
  push_error: string | null
  last_push: string | null
  error: string | null
  include_private: boolean
}

export interface BackupDone {
  committed: boolean
  commit: { id: string; message: string; time: string } | null
  facts: number
}

declare module '@/lib/api' {
  interface Commands {
    reminders_list: [{ status: string | null; limit?: number }, Reminder[]]
    reminder_add: [{ text: string; when: string | null }, Reminder]
    reminder_cancel: [{ id: string }, Reminder]
    goal_nudges: [{ id: string }, GoalNudges]
    set_goal_nudges: [{ id: string; nudges: GoalNudges }, GoalNudges]
    set_setting: [{ key: string; value: unknown }, SettingsView]
    telegram_status: [undefined, TelegramStatus]
    telegram_pair: [undefined, TelegramPairing]
    backup_status: [undefined, BackupStatus]
    backup_now: [undefined, BackupDone]
  }
}

/** Statuses of reminders still to come. */
export const UPCOMING = 'scheduled,held,folded'

/** The app's tauri event names (src-tauri/src/productivity_cmd.rs). */
export const REMINDER_EVENT = 'reminder'
export const REVIEW_READY_EVENT = 'review-ready'

/** `nudges` from the daemon settings (defaults as in lhd settings.rs when a key is missing). */
export interface Nudges {
  tone: string
  stalled_after_days: number
  stalled_frequency: string
  action_reminders: string
  action_lead_min: number
  channels: string[]
  quiet_hours: { from: string; to: string }
  quiet_days: string[]
  daily_limit: number
  /** Hours a week for planned work (change add-gantt). */
  weekly_capacity_h: number
}

export function nudgesOf(s: SettingsView): Nudges {
  const n = (s.values?.nudges ?? {}) as Partial<Nudges>
  return {
    tone: n.tone ?? 'neutral',
    stalled_after_days: n.stalled_after_days ?? 7,
    stalled_frequency: n.stalled_frequency ?? 'review_only',
    action_reminders: n.action_reminders ?? 'at_time',
    action_lead_min: n.action_lead_min ?? 15,
    channels: n.channels ?? ['app', 'brief'],
    quiet_hours: { from: n.quiet_hours?.from ?? '21:00', to: n.quiet_hours?.to ?? '09:00' },
    quiet_days: n.quiet_days ?? ['sat', 'sun'],
    daily_limit: n.daily_limit ?? 3,
    weekly_capacity_h: n.weekly_capacity_h ?? 30,
  }
}

/** `modules.productivity` values the Settings screen shows. */
export function productivityOf(s: SettingsView) {
  const p = ((s.values?.modules as Record<string, unknown> | undefined)?.productivity ?? {}) as {
    enabled?: boolean
    review_day?: string
    review_time?: string
    brief_time?: string | null
  }
  return { enabled: Boolean(p.enabled), review_day: p.review_day ?? 'sun', review_time: p.review_time ?? '18:00', brief_time: p.brief_time ?? null }
}

export const DAYS: [string, string][] = [
  ['mon', 'Пн'],
  ['tue', 'Вт'],
  ['wed', 'Ср'],
  ['thu', 'Чт'],
  ['fri', 'Пт'],
  ['sat', 'Сб'],
  ['sun', 'Вс'],
]
export const DAY_NAMES: Record<string, string> = {
  mon: 'понедельник',
  tue: 'вторник',
  wed: 'среда',
  thu: 'четверг',
  fri: 'пятница',
  sat: 'суббота',
  sun: 'воскресенье',
}
export const TONES: [string, string][] = [
  ['supportive', 'Мягкий'],
  ['neutral', 'Нейтральный'],
  ['business', 'Деловой'],
  ['coach', 'Тренер'],
]
/** Example per tone (as in the prototype's settings): how a goal reminder reads. */
export const TONE_EXAMPLE: Record<string, string> = {
  supportive: 'Если найдётся 15 минут — можно выбрать кроссовки. Без спешки.',
  neutral: 'Следующий шаг по цели «Полумарафон»: выбрать кроссовки, 30 минут.',
  business: 'Цель «Полумарафон»: следующий шаг — выбрать кроссовки (30 мин).',
  coach: 'Цель «Полумарафон» стоит 9 дней. Выберите кроссовки сегодня — 30 минут, и вы снова в графике.',
}
export const FREQUENCIES: [string, string][] = [
  ['review_only', 'Только в обзоре'],
  ['weekly', 'Раз в неделю'],
  ['every3_days', 'Раз в 3 дня'],
  ['daily', 'Каждый день'],
]
export const ACTION_REMINDERS: [string, string][] = [
  ['off', 'Не напоминать'],
  ['at_time', 'В срок'],
  ['before', 'Заранее'],
]
export const CHANNELS: [string, string][] = [
  ['app', 'Приложение'],
  ['telegram', 'Telegram'],
  ['brief', 'Утренняя сводка'],
]

const pad = (n: number) => String(n).padStart(2, '0')

/** `2026-12-02T10:00:00+03:00` → `ср, 2 дек, 10:00` (today: `сегодня, 10:00`). */
export function momentText(iso: string, now = new Date()): string {
  const day = iso.slice(0, 10)
  const time = iso.slice(11, 16)
  const today = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`
  const tm = new Date(now.getTime() + 86_400_000)
  const tomorrow = `${tm.getFullYear()}-${pad(tm.getMonth() + 1)}-${pad(tm.getDate())}`
  const [y, m, d] = day.split('-').map(Number)
  const dayText =
    day === today
      ? 'сегодня'
      : day === tomorrow
        ? 'завтра'
        : y && m && d
          ? new Date(y, m - 1, d).toLocaleDateString('ru-RU', { weekday: 'short', day: 'numeric', month: 'short' })
          : day
  return time ? `${dayText}, ${time}` : dayText
}

export const rm = {
  title: 'Напоминания',
  upcoming: 'Скоро',
  history: 'Доставленные',
  none: 'Напоминаний нет. Скажите агенту «напомни завтра в 10 …» или нажмите «Напомнить» у действия.',
  cancel: 'Отменить',
  cancelOf: (text: string) => `Отменить напоминание «${text}»`,
  cancelled: 'Напоминание отменено',
  remind: 'Напомнить',
  remindOf: (title: string) => `Напомнить: ${title}`,
  when: 'Когда',
  whenPh: 'завтра в 10, через 2 часа, в пятницу 18:00',
  whenHint: 'Время посчитает код по вашей фразе.',
  add: 'Поставить',
  added: (when: string) => `Напомню ${when}`,
  kind: (k: string) => ({ explicit: 'по просьбе', action: 'срок действия', waiting: 'проверить ожидание', goal: 'цель' })[k] ?? k,
  status: (r: Reminder) => {
    if (r.status === 'held') return r.held_until ? `ждёт конца тихих часов (${momentText(r.held_until)})` : 'ждёт конца тихих часов'
    if (r.status === 'folded') return 'войдёт в утреннюю сводку'
    if (r.status === 'briefed') return 'было в сводке'
    if (r.status === 'cancelled') return 'отменено'
    if (r.status === 'delivered') return r.late ? `доставлено с опозданием (было на ${momentText(r.due)})` : 'доставлено'
    return 'запланировано'
  },
  toastTitle: 'Напоминание',
  late: (due: string) => `было на ${momentText(due)}`,
  // goal page
  goalTitle: 'Напоминания по цели',
  asSettings: 'Как в настройках',
  own: 'Своё',
  goalMode: 'Напоминания',
  goalSaved: 'Напоминания по цели сохранены',
  tone: 'Тон',
  frequency: 'Частота',
  channels: 'Каналы',
}
