# {{ project_name }}
{% if description %}
{{ description }}
{% endif %}
Проект создан Little Helper {{ created }} по шаблону «Общий».

- `AGENTS.md` — инструкции для ассистента (их читают и Codex, и Claude Code).
- `.lh/` — настройки проекта и его память (`.lh/memory/`); приватные факты сюда не попадают.
