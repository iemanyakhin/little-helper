## Why

Phase 5 (concept §1 «навыки — открытый формат `SKILL.md` (agentskills.io) и MCP», feature table «Расширение навыков»: «Новый навык ставится одной командой и виден во всех клиентах»; Ф5 row: «Импорт навыков Claude/Hermes»). The user already keeps skills for Claude Code and Codex (`~/.claude/skills`, `~/.codex/skills`) and a public repository `iemanyakhin/little-helper-skills` (`.agents/skills/…`). Little Helper's agent cannot use any of them today. ADR 0006 removed the marketplace and signing, so skills come only from places the user names.

## What Changes

- **New crate `lh-skills`** (files only): parse `SKILL.md` (Agent Skills frontmatter: `name`, `description` required; `license`, `compatibility`, `allowed-tools`, `metadata` optional; other agents' fields such as Hermes `version`/`tags` kept as metadata), load a skill folder (bounded size and file count, symlinks never followed or copied, `.git`/`node_modules` skipped, scripts flagged), find skills in a tree (`.agents/skills/…`, Hermes `<category>/<name>/`), the installed library `<data>/skills/<name>/` (install via a temporary folder, conflict unless `force`, remove), import sources (folder, `claude`/`codex`/`hermes` aliases, git URL / `github:owner/repo[/folder]` / `URL#folder` / GitHub `tree` URLs; shallow clone into a temp folder, commit recorded) and `.lh-origin.json` (source, kind, commit, path, time).
- **Project skills**: `<project>/.lh/skills/<name>/` are seen in threads linked to that project and win over an installed skill with the same name.
- **Agent loop**: the system prompt lists skills by name and description (≤ 60, descriptions ≤ 300 characters) and tells the model to load one with the new read tool `skill_read {name, file?}` (progressive disclosure). Skill text is trusted instructions (the user installed it); scripts run only through `shell_run` and its approvals.
- **API** `/v1/skills` (list with import sources and broken folders, import, show, remove), feature `skills` in `/v1/health`.
- **CLI** `lh skills list|add|rm|show`.
- **Desktop app**: Extended screen «Расширения», section «Навыки» (list, import from a source, remove).

Out of scope: a marketplace, signing (ADR 0006); learning skills from trajectories (Ф8); exporting Little Helper skills into other agents' folders; running skill scripts outside the shell tool.

## Capabilities

### New Capabilities
- `skills-registry`: skill format, library, project skills, imports, API, the agent's view of skills.
- `cli-skills`: `lh skills …`.
- `desktop-extensions`: the Extended «Расширения» screen (this change adds its «Навыки» section).

### Modified Capabilities
None.

## Impact

- New crate `crates/lh-skills`; `lh-platform::paths::skill_sources`; `lh-proto::skills`, `compat::SKILLS`; `crates/lhd/src/skills.rs`, `skills_api.rs`, `tools/skills.rs`, a hook in `threads.rs` (system prompt), wiring in `lib.rs`; `lh-cli/src/skills.rs`; desktop UI page and Tauri commands.
