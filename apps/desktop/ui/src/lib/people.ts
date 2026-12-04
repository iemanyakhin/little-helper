// «Люди» screen data (spec: desktop-people, change add-people-v0). Wire types: lh-proto
// `people`. Dates and day counts are computed by the daemon; this file only formats them.

import type { CalendarEvent, FactSource, MemoryFact, TaskItem } from '@/lib/api'
import { plural } from '@/strings'

export interface PersonSummary {
  id: string
  /** `person`, `org` or `topic`. */
  kind: string
  name: string
  aliases: string[]
  private: boolean
  /** `YYYY-MM-DD`. */
  last_contact?: string
  days_since_contact?: number
  contact_count: number
  open_waiting: number
  /** RFC 3339 or `YYYY-MM-DD`. */
  next_meeting?: string
}

export interface PeopleList {
  people: PersonSummary[]
  today: string
}

export interface MergedEntity {
  id: string
  name: string
  aliases: string[]
  merged_at?: string
}

export interface PersonRef {
  id: string
  name: string
}

export type InteractionSource =
  | { type: 'manual' }
  | { type: 'calendar'; event_id: string }
  | { type: 'telegram'; message_id: string }
  | { type: 'chat'; thread_id: string; seq: number }

export interface InteractionView {
  id: string
  kind: string
  date: string
  people: PersonRef[]
  note: string
  source: InteractionSource
  private: boolean
  recorded_at: string
}

export interface PersonDetail {
  person: PersonSummary
  emails: string[]
  merged: MergedEntity[]
  facts: MemoryFact[]
  interactions: InteractionView[]
  waiting: (TaskItem & { waiting_person_id?: string })[]
  upcoming: CalendarEvent[]
  today: string
}

export interface NewPerson {
  name: string
  kind?: string
  aliases?: string[]
  emails?: string[]
  private?: boolean
}

export interface PersonPatch {
  name?: string
  kind?: string
  private?: boolean
}

export interface AliasChange {
  add?: string[]
  remove?: string[]
  add_emails?: string[]
  remove_emails?: string[]
}

export interface NewInteraction {
  kind?: string
  people: string[]
  date?: string
  when?: string
  note?: string
}

export interface ProposedPerson {
  name: string
  id?: string
  candidates: PersonRef[]
}

export interface ProposedFact {
  person: number
  text: string
}

export interface PeopleProposal {
  id: string
  text: string
  kind: string
  date: string
  when?: string
  people: ProposedPerson[]
  note: string
  facts: ProposedFact[]
  source: InteractionSource
  model: string
  created_at: string
  warnings?: string[]
}

export interface PersonChoice {
  id?: string
  name: string
}

export interface AcceptProposal {
  people?: PersonChoice[]
  kind?: string
  date?: string
  note?: string
  facts?: ProposedFact[]
}

export interface ProposalAccepted {
  interaction: InteractionView
  created: PersonRef[]
  facts: MemoryFact[]
}

/** `POST /v1/people/{id}/prepare` (change people-ux-p1): lists by code, summary by the model. */
export interface PersonPrep {
  person: PersonSummary
  meeting?: PersonDetail['upcoming'][number]
  facts: MemoryFact[]
  waiting: PersonDetail['waiting']
  recent: InteractionView[]
  summary?: string
  topics: string[]
  model?: string
  note?: string
}

/** `GET /v1/people/meetings` (change today-meeting-prep): the day's meetings with known persons. */
export interface DayMeetings {
  date: string
  meetings: { calendar_id: string; uid: string; instance: string; title: string; start: string; people: PersonRef[] }[]
}

/** The key that joins a calendar event and its known persons. */
export const meetingKey = (e: { calendar_id: string; uid: string; instance: string }) => `${e.calendar_id}\u0000${e.uid}\u0000${e.instance}`

/** `DELETE /v1/people/{id}` (change people-delete). */
export interface PersonDeleted {
  id: string
  name: string
  deleted_at: string
  restore_until?: string
  facts: number
  interactions_removed: number
  interactions_detached: number
}

declare module '@/lib/api' {
  interface Commands {
    person_prepare: [{ id: string }, PersonPrep]
    people_list: [{ kind?: string; q?: string }, PeopleList]
    person_create: [{ request: NewPerson }, PersonDetail]
    person_get: [{ id: string }, PersonDetail]
    person_update: [{ id: string; patch: PersonPatch }, PersonDetail]
    person_aliases: [{ id: string; change: AliasChange }, PersonDetail]
    person_merge: [{ id: string; from: string }, PersonDetail]
    person_split: [{ id: string }, PersonDetail]
    person_delete: [{ id: string; now?: boolean }, PersonDeleted]
    people_meetings: [{ date?: string } | undefined, DayMeetings]
    person_restore: [{ id: string }, PersonDetail]
    person_note: [{ id: string; note: { text: string; private?: boolean } }, MemoryFact]
    interaction_add: [{ request: NewInteraction }, InteractionView]
    interaction_delete: [{ id: string }, unknown]
    people_capture: [{ text: string }, PeopleProposal]
    people_proposals: [undefined, { proposals: PeopleProposal[] }]
    people_proposal_accept: [{ id: string; request: AcceptProposal }, ProposalAccepted]
    people_proposal_reject: [{ id: string }, unknown]
  }
}

/** App event: the daemon announced `people_changed` (payload: the version). */
export const PEOPLE_CHANGED_EVENT = 'people-changed'

export const INTERACTION_KINDS = ['meeting', 'conversation', 'message'] as const

export type PeopleSort = 'stale' | 'name'

/**
 * «давно не говорил»: never contacted first, then the longest gap; «по алфавиту»: by name.
 * Ties go by name.
 */
export function sortPeople(list: PersonSummary[], sort: PeopleSort): PersonSummary[] {
  const byName = (a: PersonSummary, b: PersonSummary) => a.name.localeCompare(b.name, 'ru')
  const gap = (p: PersonSummary) => p.days_since_contact ?? Number.POSITIVE_INFINITY
  return [...list].sort((a, b) => (sort === 'name' ? byName(a, b) : gap(b) - gap(a) || byName(a, b)))
}

/** `YYYY-MM-DD` → `3 декабря 2026`. */
export function dateText(iso?: string | null): string {
  if (!iso) return '—'
  const [y, m, d] = iso.slice(0, 10).split('-').map(Number)
  if (!y || !m || !d) return iso
  return new Date(y, m - 1, d).toLocaleDateString('ru-RU', { day: 'numeric', month: 'long', year: 'numeric' })
}

/** A meeting start (RFC 3339 or a date) → `пт, 4 дек, 10:00` (the time as the daemon wrote it). */
export function meetingText(start?: string | null): string {
  if (!start) return '—'
  const [y, m, d] = start.slice(0, 10).split('-').map(Number)
  if (!y || !m || !d) return start
  const day = new Date(y, m - 1, d).toLocaleDateString('ru-RU', { weekday: 'short', day: 'numeric', month: 'short' })
  const time = /T(\d\d:\d\d)/.exec(start)?.[1]
  return time ? `${day}, ${time}` : day
}

/** `14 дней`, `1 день`. */
export const days = (n: number) => `${n} ${plural(n, 'день', 'дня', 'дней')}`

/** Last contact as the daemon counted it. */
export function lastContactText(p: Pick<PersonSummary, 'days_since_contact' | 'last_contact'>): string {
  const n = p.days_since_contact
  if (n == null || !p.last_contact) return pe.never
  if (n <= 0) return pe.contactToday
  if (n === 1) return pe.contactYesterday
  return pe.lastContact(days(n))
}

/** A phrase or a `YYYY-MM-DD` date for `interaction_add`; empty: today (the daemon's). */
export function whenFields(s: string): { date?: string; when?: string } {
  const v = s.trim()
  if (!v) return {}
  return /^\d{4}-\d{2}-\d{2}$/.test(v) ? { date: v } : { when: v }
}

/** Comma- or newline-separated names. */
export const splitList = (s: string) =>
  s
    .split(/[,\n]/)
    .map((x) => x.trim())
    .filter(Boolean)

export function factSourceText(s: FactSource): string {
  if (s.type === 'thread') return pe.fromChat
  if (s.type === 'mcp') return pe.fromAgent
  return pe.manual
}

export function interactionSourceText(s: InteractionSource): string {
  switch (s.type) {
    case 'calendar':
      return pe.fromCalendar
    case 'telegram':
      return pe.fromTelegram
    case 'chat':
      return pe.fromChat
    default:
      return pe.manual
  }
}

/** Texts of the «Люди» screens. */
export const pe = {
  nav: 'Люди',
  title: 'Люди',
  lead: 'С кем вы общаетесь, когда говорили в последний раз и чего ждёте. Всё личное по умолчанию: облачные модели этого не видят.',
  add: 'Добавить человека',
  addTitle: 'Новый человек',
  addLead: 'Имя обязательно. Другие имена и почту можно перечислить через запятую.',
  name: 'Имя',
  aliases: 'Другие имена',
  aliasesHint: 'Ваня, Иван Петрович',
  emails: 'Почта',
  emailsHint: 'ivan@example.com',
  kindField: 'Тип',
  create: 'Добавить',
  cancel: 'Отмена',
  created: (n: string) => `Добавлен: ${n}`,
  listTitle: 'Все записи',
  search: 'Поиск по людям',
  searchHint: 'Имя, другое имя или почта',
  sort: 'Сортировка',
  sortStale: 'давно не говорил',
  sortName: 'по алфавиту',
  kindFilter: 'Кто',
  kinds: { person: 'Люди', org: 'Организации', topic: 'Темы', all: 'Все' } as Record<string, string>,
  kind: { person: 'человек', org: 'организация', topic: 'тема' } as Record<string, string>,
  empty: 'Здесь пока никого. Добавьте человека или запишите встречу — ассистент предложит, кого добавить.',
  nothingFound: 'Никого не нашлось.',
  never: 'контактов не было',
  contactToday: 'последний контакт сегодня',
  contactYesterday: 'последний контакт вчера',
  lastContact: (d: string) => `последний контакт ${d} назад`,
  waiting: (n: number) => `ждёте: ${n}`,
  nextMeeting: (s: string) => `встреча ${s}`,
  private: 'личное',
  privateHint: 'Личное: только локальные модели',
  // capture and review
  capture: 'Записать встречу',
  captureLead: 'Напишите своими словами: «вчера встретил Ивана, он ищет дизайнера». Ассистент разберёт, но ничего не сохранит без вашего «Принять».',
  captureField: 'Что было',
  capturePlaceholder: 'Вчера встретил Ивана, он ищет дизайнера',
  captureBtn: 'Разобрать',
  capturing: 'Разбираю…',
  review: 'На проверке',
  reviewLead: 'Проверьте, кого ассистент узнал, и поправьте дату, вид и заметку.',
  said: 'Вы написали',
  who: 'Кто',
  chooseWho: (n: string) => `Кто такой «${n}»`,
  choose: 'Выберите…',
  newPerson: (n: string) => `Новый человек: ${n}`,
  known: 'уже есть',
  ambiguous: 'несколько совпадений',
  date: 'Дата',
  kindOf: 'Вид',
  note: 'Заметка',
  facts: 'Факты',
  factOf: (n: string) => `Факт о ${n}`,
  removeFact: (t: string) => `Убрать факт: ${t}`,
  accept: 'Принять',
  reject: 'Отклонить',
  accepted: 'Записано',
  rejected: 'Отклонено',
  needChoice: 'Выберите, о ком речь, для каждого имени с несколькими совпадениями.',
  // person page
  back: 'Люди',
  contacts: (n: number) => `${n} ${plural(n, 'контакт', 'контакта', 'контактов')}`,
  privateToggle: 'Личное: только локальные модели',
  names: 'Имена и почта',
  addAlias: 'Добавить имя',
  aliasField: 'Новое имя',
  removeAlias: (a: string) => `Удалить имя: ${a}`,
  addEmail: 'Добавить почту',
  emailField: 'Новая почта',
  removeEmail: (a: string) => `Удалить почту: ${a}`,
  noAliases: 'Других имён нет.',
  noEmails: 'Почты нет.',
  merge: 'Объединить с…',
  mergeTitle: (n: string) => `Объединить с «${n}»`,
  mergeLead: 'Выберите запись, которая на самом деле тот же человек. Её имена, факты и встречи перейдут сюда; объединение можно отменить.',
  mergeSearch: 'Найти запись',
  mergeInto: (n: string) => `Объединить: ${n}`,
  merged: (n: string) => `Объединено: ${n}`,
  mergedList: 'Объединённые записи',
  split: 'Разделить',
  splitLabel: (n: string) => `Разделить: ${n}`,
  splitDone: (n: string) => `Отделено: ${n}`,
  remove: 'Удалить',
  removeTitle: (n: string) => `Удалить «${n}»?`,
  removeText:
    'Человек пропадёт из «Людей» и из памяти: факты о нём сотрутся, встречи только с ним удалятся, в общих встречах останутся другие. Задачи «жду от» останутся. Вернуть можно в течение 7 дней.',
  removeCancel: 'Отмена',
  removed: (n: string) => `Удалён: ${n}`,
  removedDetail: (facts: number) => (facts ? `Стёрто фактов: ${facts}` : undefined),
  restored: (n: string) => `Возвращён: ${n}`,
  factsTitle: 'Что известно',
  noFacts: 'Фактов пока нет.',
  manual: 'вручную',
  fromChat: 'из разговора',
  fromAgent: 'предложено агентом',
  fromCalendar: 'календарь',
  fromTelegram: 'Telegram',
  addNote: 'Добавить заметку',
  noteField: 'Заметка о человеке',
  notePlaceholder: 'Любит чай без сахара',
  noteAdded: 'Заметка добавлена',
  interactions: 'Встречи и разговоры',
  noInteractions: 'Пока ничего не записано.',
  interactionKind: { meeting: 'встреча', conversation: 'разговор', message: 'сообщение' } as Record<string, string>,
  deleteInteraction: (d: string) => `Удалить запись от ${d}`,
  deleted: 'Запись удалена',
  addInteraction: 'Записать встречу или разговор',
  whenField: 'Когда',
  whenHint: 'сегодня, вчера или 2026-12-01',
  interactionAdded: 'Записано',
  waitingTitle: 'Ждёте ответа',
  upcoming: 'Ближайшие встречи',
  noUpcoming: 'Встреч в ближайшие 30 дней нет.',
  duplicate: 'Это дубль',
  duplicateLabel: (t: string) => `Это дубль, забыть: ${t}`,
  duplicateDone: 'Дубль забыт (в истории памяти он остаётся)',
  /** How calendar meetings are matched (fix-acceptance-2026-12-03). */
  matchNoEmail: (names: string[]) =>
    `Почты нет — встречи из календаря засчитываются, только если участник записан именем ${names.map((n) => `«${n}»`).join(' или ')}. У многих событий участники видны только по почте: добавьте её выше.`,
  matchByEmail: (emails: string[], names: string[]) =>
    `Встречи из календаря засчитываются, если среди участников есть ${emails.join(', ')} или участник с именем ${names.map((n) => `«${n}»`).join(' или ')}.`,
  delete: 'Удалить',
  // people-ux-p1
  back2: 'Память · Люди',
  prepare: 'Подготовиться к встрече',
  prepShort: 'Подготовиться',
  prepWith: (n: string) => `Подготовиться к встрече: ${n}`,
  preparing: 'Собираю сводку…',
  prepTitle: (n: string) => `Сводка перед встречей с ${n}`,
  prepMeeting: 'Встреча',
  prepNoMeeting: 'Встречи в календаре на 30 дней вперёд нет.',
  prepKnown: 'Что известно',
  prepWaiting: 'Чего ждём',
  prepRecent: 'Последние разговоры',
  prepTopics: 'Что можно обсудить',
  prepNothing: 'Пока ничего не известно.',
  prepByModel: (m: string) => `Сводку сформулировала модель ${m}; списки собраны по вашим записям.`,
  prepHide: 'Скрыть сводку',
  prepContinue: 'Продолжить в чате',
  prepChat: (n: string) => `Помоги подготовиться к встрече с ${n}`,
  edit: 'Изменить',
  editDone: 'Готово',
  more: 'Ещё',
  addFact: '+ Факт',
  bannerProposals: (n: number) => `Предложено записать: ${n} ${plural(n, 'встреча или разговор', 'встречи или разговора', 'встреч или разговоров')}`,
  bannerOpen: 'Разобрать',
  bannerHide: 'Свернуть',
}
