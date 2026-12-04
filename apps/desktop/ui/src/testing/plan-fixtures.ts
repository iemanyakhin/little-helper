// A plan (change add-gantt) and flows (change add-reflection-sankey) as the daemon returns them,
// for Vitest, Playwright and the screenshots. Fixed date: 2026-12-01.

export const PLAN = {
  scope: 'goal',
  id: 'g-run',
  title: 'Пробежать полумарафон',
  today: '2026-12-01',
  from: '2026-11-20',
  to: '2026-12-31',
  bars: [
    { id: 'g-run', kind: 'goal', title: 'Пробежать полумарафон', section: 'Цель', start: '2026-11-20', end: '2026-12-31', start_from: 'goal', status: 'active', due: '2026-12-31', lag_days: 0, blocked: false, critical: false, editable: false },
    { id: 't-shoes', kind: 'task', title: 'Выбрать кроссовки', section: 'Подготовка', project_id: 'p-prep', start: '2026-11-24', end: '2026-11-28', start_from: 'done', status: 'done', lag_days: 0, blocked: false, critical: false, editable: false },
    { id: 't-plan', kind: 'task', title: 'Составить план тренировок', section: 'Подготовка', project_id: 'p-prep', start: '2026-12-01', end: '2026-12-03', start_from: 'today', status: 'active', estimate_min: 1440, due: '2026-12-02', lag_days: 1, blocked: false, warnings: ['late'], critical: true, editable: true },
    { id: 't-long', kind: 'task', title: 'Длинная пробежка 15 км', section: 'Подготовка', project_id: 'p-prep', start: '2026-12-05', end: '2026-12-06', start_from: 'planned', status: 'planned', estimate_min: 960, lag_days: 0, blocked_by: ['t-plan'], blocked: true, warnings: ['blocked', 'starts_before_blocker'], critical: true, editable: true },
    { id: 't-sign', kind: 'task', title: 'Записаться на забег', section: 'Подготовка', project_id: 'p-prep', start: '2026-12-01', end: '2026-12-10', start_from: 'today', status: 'active', due: '2026-12-10', lag_days: 0, blocked: false, critical: false, editable: true },
  ],
  milestones: [
    { id: 'meeting:c:u:i', kind: 'meeting', title: 'Встреча с тренером', date: '2026-12-04', done: false, editable: false, time: '10:00' },
    { id: 'ms-1', kind: 'milestone', title: 'Форма готова', date: '2026-12-15', done: false, editable: true, owner_id: 'p-prep' },
    { id: 'kr-long', kind: 'key_result', title: 'Длинная пробежка 20 км', date: '2026-12-20', done: false, editable: true, owner_id: 'g-run' },
    { id: 'target:g-run', kind: 'goal_target', title: 'Срок цели: Пробежать полумарафон', date: '2026-12-31', done: false, editable: false, owner_id: 'g-run' },
  ],
  links: [
    { from: 't-plan', to: 't-long', status: 'confirmed' },
    { from: 't-shoes', to: 't-sign', status: 'proposed', reason: 'сначала кроссовки' },
  ],
  weeks: [
    { start: '2026-11-30', end: '2026-12-06', hours: 32, plan_hours: 24, meeting_hours: 3, capacity_h: 30, over: true },
    { start: '2026-12-07', end: '2026-12-13', hours: 6, plan_hours: 2, meeting_hours: 1, capacity_h: 30, over: false },
  ],
  capacity_h: 30,
  critical: ['t-plan', 't-long'],
  projects: [{ id: 'p-prep', outcome: 'Подготовка' }],
}

const week = {
  period: 'week',
  from: '2026-11-30',
  to: '2026-12-06',
  label: '30 ноя – 6 дек 2026',
  measure: 'hours',
  view: 'activity',
  nodes: [
    { id: 'period', kind: 'period', label: '30 ноя – 6 дек 2026', value: 20 },
    { id: 'area:work', kind: 'area', label: 'Работа', value: 12 },
    { id: 'area:personal', kind: 'area', label: 'Личное', value: 6 },
    { id: 'area:none', kind: 'area', label: 'Без сферы', value: 2 },
    { id: 'project:ws:site', kind: 'project', label: 'Сайт', value: 12 },
    { id: 'project:tp:run', kind: 'project', label: 'Подготовка', value: 6 },
    { id: 'project:none', kind: 'project', label: 'Без проекта', value: 2 },
    { id: 'activity:meetings', kind: 'activity', label: 'Встречи', value: 11 },
    { id: 'activity:tasks', kind: 'activity', label: 'Задачи', value: 9 },
  ],
  links: [
    { source: 'period', target: 'area:work', value: 12 },
    { source: 'period', target: 'area:personal', value: 6 },
    { source: 'period', target: 'area:none', value: 2 },
    { source: 'area:work', target: 'project:ws:site', value: 12 },
    { source: 'area:personal', target: 'project:tp:run', value: 6 },
    { source: 'area:none', target: 'project:none', value: 2 },
    { source: 'project:ws:site', target: 'activity:meetings', value: 8 },
    { source: 'project:ws:site', target: 'activity:tasks', value: 4 },
    { source: 'project:tp:run', target: 'activity:meetings', value: 1 },
    { source: 'project:tp:run', target: 'activity:tasks', value: 5 },
    { source: 'project:none', target: 'activity:meetings', value: 2 },
  ],
  totals: [
    { kind: 'tasks', label: 'Задачи', count: 7, hours: 9 },
    { kind: 'meetings', label: 'Встречи', count: 9, hours: 11 },
  ],
  total: 20,
}

export const FLOWS = {
  current: week,
  previous: {
    ...week,
    from: '2026-11-23',
    to: '2026-11-29',
    label: '23–29 ноя 2026',
    total: 14,
    nodes: week.nodes.map((n) => ({ ...n, value: Math.round(n.value * 0.7) })),
    links: week.links.map((l) => ({ ...l, value: Math.max(1, Math.round(l.value * 0.7)) })),
  },
  unassigned: [
    { key: 'c:plan:1', title: 'Планёрка', date: '2026-12-01', minutes: 60, attendees: 4, suggestions: ['ws:site'] },
    { key: 'c:coffee:1', title: 'Кофе с Олей', date: '2026-12-03', minutes: 60, attendees: 1, suggestions: [] },
  ],
  projects: [
    { key: 'ws:site', name: 'Сайт' },
    { key: 'tp:run', name: 'Подготовка' },
  ],
}
