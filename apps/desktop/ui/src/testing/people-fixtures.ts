// Fixtures of the «Люди» screens (desktop-people, add-people-v0) for Vitest and the WebKit e2e.
// The fake's today is 2026-12-03.

const ivanRef = { id: 'p-ivan', name: 'Иван Петров' }

export const PEOPLE = [
  {
    id: 'p-ivan',
    name: 'Иван Петров',
    aliases: ['Ваня'],
    emails: ['ivan@example.com'],
    private: true,
    facts: [
      {
        id: 'f-ivan-1',
        text: 'Иван ищет дизайнера для сайта',
        kind: 'person',
        entities: ['Иван Петров'],
        scope: 'global',
        valid_from: '2026-11-19',
        valid_to: null,
        recorded_at: '2026-11-19T12:00:00Z',
        source: { type: 'thread', thread_id: 'th-1', seq: 4 },
        confidence: 1,
        private: true,
        pinned: false,
      },
      {
        id: 'f-ivan-2',
        text: 'Пьёт чай без сахара',
        kind: 'person',
        entities: ['Иван Петров'],
        scope: 'global',
        valid_from: '2026-11-10',
        valid_to: null,
        recorded_at: '2026-11-10T12:00:00Z',
        source: { type: 'manual' },
        confidence: 1,
        private: false,
        pinned: false,
      },
    ],
    interactions: [
      {
        id: 'int-ivan-1',
        kind: 'meeting',
        date: '2026-11-19',
        people: [ivanRef],
        note: 'Обсудили сайт',
        source: { type: 'manual' },
        private: true,
        recorded_at: '2026-11-19T12:00:00Z',
      },
    ],
    waiting: [
      {
        id: 't-wait-1',
        title: 'Макет от Ивана',
        status: 'waiting',
        contexts: [],
        waiting_on: 'Иван',
        waiting_person_id: 'p-ivan',
        created_at: '2026-11-20T10:00:00Z',
        updated_at: '2026-11-20T10:00:00Z',
      },
    ],
    upcoming: [
      {
        calendar_id: 'cal-1',
        account_id: 'acc-1',
        calendar: 'Работа',
        uid: 'ev-1',
        instance: 'ev-1',
        title: 'Созвон с Иваном',
        start: '2026-12-05T10:00:00+03:00',
        end: '2026-12-05T10:30:00+03:00',
        all_day: false,
        status: 'confirmed',
        busy: true,
        recurring: false,
      },
    ],
  },
  { id: 'p-ivan2', name: 'Иван Сидоров', private: true },
  {
    id: 'p-anna',
    name: 'Анна Смирнова',
    private: false,
    interactions: [
      {
        id: 'int-anna-1',
        kind: 'conversation',
        date: '2026-12-02',
        people: [{ id: 'p-anna', name: 'Анна Смирнова' }],
        note: '',
        source: { type: 'chat', thread_id: 'th-2', seq: 7 },
        private: false,
        recorded_at: '2026-12-02T12:00:00Z',
      },
    ],
  },
  {
    id: 'p-ivanp',
    name: 'Иван П.',
    aliases: ['@ivanp'],
    private: true,
    interactions: [
      {
        id: 'int-ivanp-1',
        kind: 'message',
        date: '2026-11-30',
        people: [{ id: 'p-ivanp', name: 'Иван П.' }],
        note: 'Прислал ссылку на портфолио',
        source: { type: 'telegram', message_id: 'm-1' },
        private: true,
        recorded_at: '2026-11-30T12:00:00Z',
      },
    ],
  },
  { id: 'p-north', name: 'Студия «Север»', kind: 'org', private: false },
]

/** A pending capture whose «Иван» matches two people. */
export const PROPOSALS = [
  {
    id: 'pp-1',
    text: 'Вчера встретил Ивана, он ищет дизайнера',
    kind: 'meeting',
    date: '2026-12-02',
    when: 'вчера',
    people: [
      {
        name: 'Иван',
        candidates: [
          { id: 'p-ivan', name: 'Иван Петров' },
          { id: 'p-ivan2', name: 'Иван Сидоров' },
        ],
      },
    ],
    note: 'Встретились в кафе',
    facts: [{ person: 0, text: 'Ищет дизайнера' }],
  },
]
