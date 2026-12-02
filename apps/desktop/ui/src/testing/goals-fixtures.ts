// Goals for tests, e2e runs and the prototype comparison (desktop-goals).

export const RUN = {
  id: 'g-run',
  title: 'Пробежать полумарафон к маю',
  framework_title: 'WOOP®',
  goal: { framework: 'woop', target: { text: 'к маю', value: '2027-05-01' } },
  key_results: [{ title: 'Длинная пробежка', unit: 'км', start: 0, target: 21, current: 12, history: [8, 10, 12], trend: 'up' }],
  progress: { expected_percent: 64, trend: 'up' },
  next_action: { id: 't-shoes', title: 'Выбрать беговые кроссовки', status: 'next', contexts: ['@компьютер'], created_at: '', updated_at: '' },
}

export const PROPOSAL = {
  refined_title: 'Пробежать полумарафон 21,1 км к маю',
  key_results: [{ title: 'Тренировки в неделю', kind: 'metric', unit: 'раз', start: 0, target: 3 }],
  if_then: [{ if: 'вечером нет сил', then: '15 минут лёгкой пробежки' }],
  checks: [{ id: 'has_deadline', ok: true }],
  obstacles: ['Усталость после работы'],
  next_action: { title: 'Записаться на забег', context: '@компьютер', estimate_min: 15, due: { text: 'в субботу', value: '2026-12-05' } },
}

/** More goals for the list (prototype goals.html: on track, paused without a next action). */
export const ENGLISH = {
  id: 'g-eng',
  title: 'Английский: уровень B2 к сентябрю',
  framework_title: 'OKR',
  goal: { framework: 'okr', target: { text: 'к сентябрю', value: '2027-09-01' } },
  key_results: [{ title: 'Занятия', start: 0, target: 120, current: 34 }],
  progress: { expected_percent: 28, trend: 'up' },
  next_action: { id: 't-eng', title: 'Урок с преподавателем', status: 'next', contexts: ['@дом'], created_at: '', updated_at: '' },
}

export const READING = {
  id: 'g-read',
  title: 'Читать 20 книг в год',
  goal: { status: 'paused' },
  key_results: [{ title: 'Книги', start: 0, target: 20, current: 14 }],
  progress: { schedule: 'none', next_reflection: null },
}
