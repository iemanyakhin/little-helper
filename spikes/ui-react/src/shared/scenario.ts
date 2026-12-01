// Shared (identical in both spikes): scripted agent replies and seeded history.

import type { Approval, Message, Part, ToolCall } from './types'

export type ScriptStep =
  | { kind: 'tool'; tool: ToolCall }
  | { kind: 'token'; t: string }
  | { kind: 'approval'; approval: Approval }

const SENTENCES = [
  'Посмотрел заметки за неделю и календарь на завтра.',
  'Встреча с Анной перенесена на четверг, 15:00, — это уже есть в календаре.',
  'Из открытых задач самая срочная — отчёт для бухгалтерии, срок в пятницу.',
  'Предлагаю начать с него: черновик почти готов, осталось сверить цифры за ноябрь.',
  'Во входящих пять новых записей, две из них похожи на одну и ту же мысль про отпуск.',
  'Факт «Анна предпочитает утренние встречи» я взял из памяти, источник — переписка от 12 ноября.',
  'Если хотите, разберу входящие сейчас: это займёт около двух минут.',
  'Для цели «Пробежать полумарафон» на этой неделе запланированы три тренировки.',
  'Длинные русские строки вроде «Синхронизировать настройки приватности и маршрутизации» не должны ломать вёрстку.',
  'Ничего не отправлял наружу: все данные остались на устройстве.',
  'Итог: два действия на сегодня, одно ожидание и одна заметка на потом.',
  'Проверил, что дата 4 декабря 2026 года — это пятница.',
]

export function tokenize(text: string): string[] {
  return text.match(/\s*\S+/g) ?? []
}

/** Deterministic PRNG (mulberry32) so both UIs get identical content. */
export function rng(seed: number): () => number {
  let a = seed >>> 0
  return () => {
    a = (a + 0x6d2b79f5) >>> 0
    let t = a
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

function paragraph(r: () => number, sentences: number): string {
  const out: string[] = []
  for (let i = 0; i < sentences; i++) out.push(SENTENCES[Math.floor(r() * SENTENCES.length)])
  return out.join(' ')
}

function tools(seq: number): ToolCall[] {
  return [
    {
      id: `t${seq}-1`,
      name: 'memory.search',
      label: 'Ищу в памяти',
      summary: '2 источника',
      detail: '{ "query": "встречи на неделе", "limit": 8 }',
      status: 'done',
      ms: 400,
    },
    {
      id: `t${seq}-2`,
      name: 'calendar.read',
      label: 'Смотрю календарь',
      summary: '3 события',
      detail: '{ "from": "2026-12-02", "to": "2026-12-04" }',
      status: 'done',
      ms: 300,
    },
  ]
}

export function sampleApproval(seq: number): Approval {
  return {
    id: `a${seq}`,
    title: 'Изменить файл notes/plan.md',
    skill: 'Файлы',
    dest: 'на устройстве',
    reversible: true,
    path: 'notes/plan.md',
    status: 'pending',
    diff: [
      { kind: 'ctx', text: '## Неделя 49' },
      { kind: 'ctx', text: '' },
      { kind: 'del', text: '- [ ] Встреча с Анной — среда, 11:00' },
      { kind: 'add', text: '- [ ] Встреча с Анной — четверг, 15:00' },
      { kind: 'ctx', text: '- [ ] Отчёт для бухгалтерии — до пятницы' },
      { kind: 'add', text: '- [ ] Сверить цифры за ноябрь' },
    ],
  }
}

export function wantsApproval(userText: string): boolean {
  return /заметк|файл|план/i.test(userText)
}

/** ~300 tokens (≈6 s at 20 ms/token), two tool calls, optional approval. */
export function replyScript(userText: string, seq: number, approval?: boolean): ScriptStep[] {
  const r = rng(seq + 1)
  const steps: ScriptStep[] = tools(seq).map((tool) => ({ kind: 'tool', tool }))
  for (const t of tokenize(paragraph(r, 12))) steps.push({ kind: 'token', t })
  if (approval ?? wantsApproval(userText)) {
    steps.push({ kind: 'approval', approval: sampleApproval(seq) })
    for (const t of tokenize(' Готово: план обновлён, встреча перенесена.')) steps.push({ kind: 'token', t })
  }
  return steps
}

/** Seeded history of `n` messages (alternating user / assistant). */
export function seedHistory(n: number): Message[] {
  const r = rng(42)
  const out: Message[] = []
  for (let i = 0; i < n; i++) {
    if (i % 2 === 0) {
      out.push({ id: `h${i}`, role: 'user', parts: [{ kind: 'text', text: paragraph(r, 1 + Math.floor(r() * 2)) }] })
      continue
    }
    const parts: Part[] = []
    if (i % 5 === 1) for (const tool of tools(i)) parts.push({ kind: 'tool', tool })
    parts.push({ kind: 'text', text: paragraph(r, 2 + Math.floor(r() * 6)) })
    if (i % 25 === 3) parts.push({ kind: 'approval', approval: { ...sampleApproval(i), status: 'allowed' } })
    out.push({ id: `h${i}`, role: 'assistant', parts })
  }
  return out
}
