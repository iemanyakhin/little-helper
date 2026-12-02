# {{ project_name }}
{% if description %}
{{ description }}
{% endif %}
Язык: {{ language }}. Лицензия: {{ license }}.

## Как работаем

Разработка через спецификации (OpenSpec): каждое изменение поведения — папка в
`openspec/changes/<имя>/` (proposal, design, specs, tasks), текущее поведение — в `openspec/specs/`.
Инструкции для агентов — в `AGENTS.md` (Claude Code читает его через `CLAUDE.md`).
