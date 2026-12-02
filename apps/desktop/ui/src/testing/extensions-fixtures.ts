// Fixtures of the «Расширения» screen (desktop-extensions) for Vitest and the WebKit e2e.

export const SKILLS = [
  { name: 'weekly-review-coach', description: 'Coach the weekly review.', has_scripts: false, origin: { source: 'github:x/y', kind: 'git', imported_at: '2026-12-02T10:00:00Z' } },
  { name: 'pdf-tools', description: 'Work with PDF files.', has_scripts: true },
]

export const SERVERS = [
  {
    name: 'github',
    transport: 'http',
    target: 'https://api.githubcopilot.com/mcp/',
    state: 'connected',
    tools: 2,
    protocol: '2026-07-28',
    toolList: [
      { name: 'list_issues', exposed: 'mcp__github__list_issues', description: 'List issues.', risk: 'read', hidden: false, risk_from: 'read_only_hint' },
      { name: 'create_issue', exposed: 'mcp__github__create_issue', description: 'Create an issue.', risk: 'external', hidden: false, risk_from: 'default' },
    ],
  },
  { name: 'fs', transport: 'stdio', target: 'npx server-fs', state: 'error', error: 'cannot start `npx`', missing_secrets: ['fs-token'] },
]

export const ROUTING = {
  configured: true,
  policy: { classes: { default: ['chatgpt/gpt-6'], fast: ['ollama/qwen3.5:4b'] }, budget: { daily_usd: 1 } },
  task_classes: { chat: 'default', brief: 'fast', code: 'deep' },
  spend: { today_usd: 1.2, month_usd: 3.4, daily_limit_usd: 1, exceeded: true },
  recent: [
    {
      requested: 'auto',
      model: 'ollama/qwen3.5:4b',
      task: 'chat',
      origin: 'interactive',
      steps: [],
      downgraded: true,
      notice: 'Ответ модели ollama/qwen3.5:4b вместо запрошенной: лимит',
      at: '2026-12-02T10:00:00Z',
    },
  ],
}

