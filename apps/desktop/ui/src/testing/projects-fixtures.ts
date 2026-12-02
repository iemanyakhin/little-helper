// Workspace projects for tests and e2e runs (desktop-projects, workspace-links).

export const OUTCOME_Q4 = { id: 'p-q4', outcome: 'Сводка Q4' }
export const OUTCOME_SITE = { id: 'p-site', outcome: 'Запустить сайт' }

/** A project with a dirty repo, one fact, one outcome with an open action, a goal and a thread. */
export const REPORT = {
  workspace: {
    id: 'ws-report',
    name: 'Отчёт',
    path: '/Users/me/Documents/Little Helper/Отчёт',
    template: 'documents',
    created_at: '2026-11-20T09:00:00Z',
    last_opened_at: '2026-12-01T18:00:00Z',
    status: 'ok',
    memory_scope: 'project:ws-report',
  },
  git: { repo: true, branch: 'main', clean: false, changed: 2, remote: 'git@github.com:me/report.git', last_commit: 'Черновик раздела 2' },
  facts: [
    {
      id: 'f-pages',
      text: 'Цифры в отчёте — со ссылками на страницы',
      kind: 'preference',
      entities: [],
      scope: 'project:ws-report',
      valid_from: '2026-11-20T09:00:00Z',
      valid_to: null,
      source: { type: 'manual' },
      private: false,
      pinned: false,
    },
  ],
  outcomes: [
    {
      project: { ...OUTCOME_Q4, status: 'active', created_at: '2026-11-20T09:00:00Z', updated_at: '2026-11-20T09:00:00Z' },
      open_actions: [
        { id: 't-pdf', title: 'Собрать PDF', status: 'next', contexts: ['@компьютер'], created_at: '2026-11-20T09:00:00Z', updated_at: '2026-11-20T09:00:00Z' },
      ],
    },
  ],
  goals: [{ id: 'g-q4', title: 'Закрыть квартал без авралов', status: 'active' }],
  threads: [
    { id: 'th-report', title: 'План сводки', status: 'idle', created_at: '2026-11-30T10:00:00Z', updated_at: '2026-11-30T10:00:00Z', workspace_id: 'ws-report', workspace: 'Отчёт' },
  ],
  post_create: [],
}

/** A code project with a pending post-create command and no git changes. */
export const APP = {
  workspace: {
    id: 'ws-app',
    name: 'little-helper',
    path: '/Users/me/Projects/little-helper',
    template: 'code',
    created_at: '2026-11-01T09:00:00Z',
    status: 'ok',
    memory_scope: 'project:ws-app',
  },
  git: { repo: true, branch: 'main', clean: true, changed: 0 },
  post_create: ['cargo init --vcs none'],
}
