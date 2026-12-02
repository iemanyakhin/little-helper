// Fake daemon data for the prototype comparison (compare/compare.spec.ts): the same people,
// tasks and facts as docs/design/prototypes/screens.js, in the shapes the daemon returns.
import type { FakeOptions } from '../src/testing/fake-tauri.ts'

const d = new Date()
const p2 = (k: number) => String(k).padStart(2, '0')
const iso = (x: Date) => `${x.getFullYear()}-${p2(x.getMonth() + 1)}-${p2(x.getDate())}`
const plus = (days: number) => iso(new Date(d.getTime() + days * 86_400_000))
/** Today at `hm` in the machine's zone with its offset, as the daemon writes event times. */
const at = (hm: string) => {
  const off = -new Date(`${plus(0)}T${hm}:00`).getTimezoneOffset()
  return `${plus(0)}T${hm}:00${off >= 0 ? '+' : '-'}${p2(Math.floor(Math.abs(off) / 60))}:${p2(Math.abs(off) % 60)}`
}

/** The morning brief (prototype's agent line as the brief text); shown by the `today-brief` pair. */
export const BRIEF: FakeOptions['brief'] = {
  text: 'Доброе утро! Сегодня 3 встречи и 2 срока, во входящих 5. Начните с плана отчёта для Анны — до созвона в 15:00 есть окно 11:30–12:00. После обеда позвоните в клинику: она работает до 13:00.',
  created_at: `${plus(0)}T08:00:00`,
  model: 'chatgpt/gpt-6-luna',
}

export const DATA: FakeOptions = {
  productivity: true,
  calendar: {
    events: [
      { title: 'Планёрка', start: at('09:30'), end: at('09:45') },
      { title: 'Обед с Олегом', start: at('12:00'), end: at('13:00'), location: 'Кафе «Хлеб и вино»' },
      { title: 'Созвон с Анной: отчёт Q4', start: at('15:00'), end: at('16:00'), location: 'Zoom' },
      { title: 'Тренировка: интервалы', start: at('18:30'), end: at('19:30'), location: 'Стадион' },
    ],
  },
  facts: [
    { id: 'f-1', text: 'Анна Иванова — руководитель, отчёты ждёт по пятницам до 18:00.', kind: 'person', pinned: true },
    { id: 'f-2', text: 'В отчётах используйте оформление по ГОСТ 7.32.', kind: 'preference', pinned: true },
    { id: 'f-3', text: 'Конец рабочего дня — 18:00; «утро» значит 09:00.', kind: 'rule' },
    { id: 'f-4', text: 'Бегаете 2–3 раза в неделю, длинная пробежка — по субботам.', kind: 'fact' },
    { id: 'f-5', text: 'Олег — прораб по ремонту кухни, телефон в контактах.', kind: 'person' },
  ],
  candidates: [
    { id: 'p1', text: 'Созвоны с Анной обычно в 15:00 по вторникам.', kind: 'fact' },
    { id: 'p2', text: 'Предпочитаете короткие письма без вступлений.', kind: 'preference' },
    { id: 'p3', text: 'Размер беговых кроссовок — 43.', kind: 'fact' },
  ],
  threads: [
    {
      id: 'th-q4',
      title: 'Отчёт Q4',
      events: [
        { type: 'user_message', text: 'Подготовь письмо Анне с планом отчёта Q4 и добавь в plan.md раздел «Факт Q4» из q4.csv.' },
        { type: 'turn_started', turn_id: 't1', model: 'chatgpt/gpt-6-luna', user_seq: 1 },
        { type: 'memory_context', turn_id: 't1', fact_ids: ['f-1', 'f-2', 'f-3'] },
        { type: 'tool_call', turn_id: 't1', call_id: 'c0', tool: 'memory_search', args: { query: 'Анна отчёт Q4' } },
        { type: 'tool_result', turn_id: 't1', call_id: 'c0', tool: 'memory_search', content: '3 hits', is_error: false, duration_ms: 120 },
        { type: 'tool_call', turn_id: 't1', call_id: 'c1', tool: 'fs_read', args: { path: 'q4.csv' } },
        { type: 'tool_result', turn_id: 't1', call_id: 'c1', tool: 'fs_read', content: '12 rows', is_error: false, duration_ms: 40 },
        {
          type: 'assistant_message',
          turn_id: 't1',
          text: 'План письма Анне:\n\n1. **Итоги квартала** — выручка 1,24 млн ₽, на 6% выше плана.\n2. **Отклонения** — расходы на подрядчиков выше на 18%, причина — перенос сроков ремонта офиса.\n3. **Риски Q1** — два крупных счёта переходят на январь.\n\nОформил по ГОСТ, как вы просили. Письмо отправлю после вашей проверки — сначала файл:',
          partial: false,
        },
        { type: 'tool_call', turn_id: 't1', call_id: 'c2', tool: 'fs_write', args: { path: 'notes/plan.md', content: '…' } },
        {
          type: 'approval_requested',
          turn_id: 't1',
          call_id: 'c2',
          tool: 'fs_write',
          args: { path: 'notes/plan.md', content: '…' },
          risk: 'write',
          details:
            '--- a/notes/plan.md\n+++ b/notes/plan.md\n@@ -1,3 +1,5 @@\n # План Q4\n-Факт: —\n+## Факт Q4\n+Выручка: 1 240 000\n+Подрядчики: 318 500\n',
        },
      ],
    },
    {
      id: 'th-run',
      title: 'Кроссовки для бега',
      events: [
        { type: 'user_message', text: 'Подбери 3 модели беговых кроссовок' },
        { type: 'turn_started', turn_id: 'r1', model: 'chatgpt/gpt-6-luna', user_seq: 1 },
        { type: 'assistant_message', turn_id: 'r1', text: 'Вот три модели…', partial: false },
        { type: 'turn_finished', turn_id: 'r1', stop_reason: 'end_turn', usage: { input_tokens: 1120, output_tokens: 310 } },
      ],
    },
  ],
  usage: {
    days: 14,
    from: plus(-13),
    to: plus(0),
    models: [
      { model: 'chatgpt/gpt-6-luna', turns: 412, input_tokens: 1204300, output_tokens: 211800, cost_usd: 2.87 },
      { model: 'openrouter/mistral-nemo', turns: 38, input_tokens: 96100, output_tokens: 18400, cost_usd: 0.36 },
    ],
    per_day: [0.12, 0.31, 0.08, 0.22, 0.45, 0.05, 0.02, 0.18, 0.29, 0.36, 0.14, 0.27, 0.33, 0.41].map((c, i) => ({
      date: plus(i - 13),
      turns: 10 + i,
      input_tokens: 9000 * (i + 1),
      output_tokens: 1200 * (i + 1),
      cost_usd: c,
    })),
    total: { turns: 450, input_tokens: 1300400, output_tokens: 230200, cost_usd: 3.23 },
    unpriced: [],
  },
  mcpLog: [
    { time: `${plus(0)}T08:18:44Z`, client: 'claude', tool: 'memory_search', query: 'стиль писем Анне', results: 3 },
    { time: `${plus(0)}T08:05:02Z`, client: 'cursor', tool: 'memory_search', query: 'ГОСТ оформление отчёта', results: 1 },
    { time: `${plus(0)}T07:51:17Z`, client: 'codex', tool: 'memory_get', query: 'f-3', results: 1 },
    { time: `${plus(0)}T07:12:40Z`, client: 'claude', tool: 'memory_search', query: 'проект квартира подрядчик', results: 2 },
    { time: `${plus(0)}T06:58:03Z`, client: 'cursor', tool: 'memory_search', query: 'размер кроссовок', results: 0 },
  ],
  inbox: [
    { id: 'a', text: 'отчет q4 анне до пятницы', channel: 'hotkey', created_at: `${plus(0)}T06:12:00Z` },
    { id: 'b', text: 'посмотреть кроссовки для бега, старые совсем стёрлись', channel: 'telegram', created_at: `${plus(-1)}T18:40:00Z` },
    { id: 'c', text: 'Олег прислал смету, надо ответить', channel: 'app', created_at: `${plus(-1)}T15:05:00Z` },
    { id: 'd', text: 'идея: автоматически собирать фото с телефона в архив по месяцам', channel: 'hotkey', created_at: `${plus(-3)}T10:00:00Z` },
  ],
  suggestions: {
    a: { kind: 'action', next_action: 'Отправить Анне черновик отчёта Q4', context: '@компьютер', estimate_min: 45, reason: '«до пятницы» → пятница 18:00', due: { text: 'до пятницы', value: plus(3), display: 'пт, 18:00' }, model: 'chatgpt/gpt-6-luna' },
    b: { kind: 'action', next_action: 'Выбрать беговые кроссовки (2–3 модели)', context: '@компьютер', estimate_min: 30, reason: 'связь с целью по сущности «бег»', model: 'chatgpt/gpt-6-luna' },
    c: { kind: 'action', two_minute: true, next_action: 'Ответить Олегу: смета получена, вопросы по пунктам 4 и 7', context: '@компьютер', estimate_min: 2, reason: 'Правило двух минут', model: 'chatgpt/gpt-6-luna' },
    d: { kind: 'someday', next_action: 'Автоматизировать архив фото по месяцам', reason: 'нет срока и следующего шага', model: 'chatgpt/gpt-6-luna' },
  },
  tasks: [
    { id: 'k1', title: 'Отправить Анне план отчёта Q4', contexts: ['@компьютер'], estimate_min: 25, due: { text: 'сегодня', value: plus(0), display: 'сегодня' } },
    { id: 'k2', title: 'Позвонить в клинику, перенести приём', contexts: ['@телефон'], estimate_min: 5 },
    { id: 'k3', title: 'Выбрать беговые кроссовки (2–3 модели)', contexts: ['@компьютер'], estimate_min: 30 },
    { id: 'k4', title: 'Прочитать замечания юриста к договору аренды', contexts: ['@компьютер'], estimate_min: 20, due: { text: 'в четверг', value: plus(2), display: 'чт' } },
    { id: 'k5', title: 'Купить батарейки для датчиков дыма', contexts: ['@город'], estimate_min: 10 },
    { id: 'k6', title: 'Свести расходы за ноябрь в таблицу', contexts: ['@компьютер'] },
    { id: 'k7', title: 'Написать маме про выходные', contexts: ['@телефон'] },
    { id: 'k8', title: 'Разобрать шкаф с документами', contexts: ['@дом'] },
    { id: 'k9', title: 'Смета ремонта кухни', status: 'waiting', waiting_on: 'Олег', due: { text: 'сегодня', value: plus(0), display: 'сегодня' } },
  ],
}
