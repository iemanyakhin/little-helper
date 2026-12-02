# {{ project_name }} — instructions for coding agents
{% if description %}
{{ description }}
{% endif %}
Language: {{ language }}. License: {{ license }}.

## Workflow (spec-driven, OpenSpec)

1. No feature work without a change in `openspec/changes/<name>/` (proposal, specs delta, design, tasks).
2. Every `#### Scenario` maps to at least one automated test; name tests after the scenario.
3. Implement task by task, tick `- [x]` in `tasks.md` as you go.
4. Before finishing: `openspec validate --all --strict` and the project's checks must pass.
5. Archive (`openspec archive <name>`) only after the checks are green.

## OpenSpec skill

If the `openspec` CLI is installed, `openspec init --tools codex,claude` adds its slash commands
and skills for Codex and Claude Code; `openspec list`, `openspec show <change>` and
`openspec validate <change> --strict` work without them.

## Rules

- Keep changes small and tested; no secrets in git or logs.
- Project facts for Little Helper live in `.lh/memory/` (memory scope `project:{{ project_id }}`).
