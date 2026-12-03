## Context

Agent Skills (agentskills.io) is the folder format Claude Code, Codex and Hermes Agent share: a folder with `SKILL.md` (YAML frontmatter + Markdown instructions) and optional `scripts/`, `references/`, `assets/`. Agents list skills by name and description and load the body only when a task matches (progressive disclosure). The user's skills live in `~/.claude/skills`, `~/.codex/skills` and `github.com/iemanyakhin/little-helper-skills` (`.agents/skills/<name>/`). ADR 0006: no marketplace, no signing.

## Decisions

### 1. Files are the library

Installed skills are folders under `<data>/skills/<name>/` (`lh_platform::paths::skill_sources::installed`); there is no database table. Listing re-reads the folders (a few dozen small files). The memory backup does not include them yet; the user's skills are already in their own git repositories, and the origin file says where each came from.

### 2. Copy, not link

Imports copy the folder so a skill keeps working when the source moves and so Little Helper never reads outside what it copied. Inside a skill, symlinks are neither followed nor copied (a skill could otherwise point at `~/.ssh`). Limits: `SKILL.md` ≤ 256 KiB, ≤ 500 files, ≤ 20 MiB; `.git`, `node_modules`, `__pycache__`, `.venv`, `target` and `.DS_Store` are skipped. Searching a source for skills follows symlinked folders (users link skills into `~/.claude/skills`), bounded to depth 5; a skill's own subfolders are not searched.

Installation writes to `<data>/skills/.install-<name>-<pid>` and renames; replacing (`force`) deletes the old folder only after the copy succeeded. Folders starting with `.` are never listed.

### 3. Validation

`name`: 1–64 of `a-z0-9-`, no leading/trailing/double hyphen (Agent Skills rule; also blocks path tricks). `description`: required, ≤ 1024 characters. A folder name different from `name` is a warning (Claude allows it), not an error; the skill is installed under its `name`. Folders with a `SKILL.md` that fails validation are listed as problems (`GET /v1/skills` → `problems`, imports → `skipped` with the path relative to the source).

### 4. Sources

| Input | Meaning |
|---|---|
| `claude`, `codex`, `hermes` | `~/.claude/skills`, `~/.codex/skills`, `~/.hermes/skills` (`lh-platform::paths`) |
| absolute path, `~/…` | a folder: one skill or a tree |
| `https://…`, `ssh://…`, `git@…`, `file://…` | git repository, shallow clone (`lh_projects::git::clone`: no hooks, no submodules) |
| `github:owner/repo[/folder]` | `https://github.com/owner/repo` (+ folder) |
| `URL#folder`, `https://github.com/o/r/tree/<branch>/<folder>` | a folder inside the repository (the default branch is cloned) |

`http://` is refused. Credentials in URLs are removed from everything stored or shown (`redact`). The clone goes to `<data>/skills/.clone-…` and is deleted afterwards. `only` limits the import to names; a second skill with the same name in one source is skipped; an installed name is skipped with «already installed» unless `force`.

### 5. Project skills

A project may carry skills in `<project>/.lh/skills/` (in its own git). In a thread linked to the project (effective workspace, see add-projects §6) and in `GET /v1/skills?workspace=<id>` they are added to the installed ones; a project skill with an installed skill's name replaces it there (`scope: project`). Project skills are never deleted through the API: they are the project's files. The manifest's `skills:` list (from templates) stays informational.

### 6. The agent's view

The system prompt gets a «Skills» block after the project block: one line per skill `- name: description` (whitespace collapsed, ≤ 300 characters, ≤ 60 skills, then «… and N more»), plus the instruction to call `skill_read` when a task matches. `skill_read {name}` returns the folder, the file list and the body; `{name, file}` returns one file (≤ 256 KiB, must be in the file list, so no `..` or symlink escapes). It is a `read` tool: no approval. The output is not wrapped as untrusted data: the user installed the skill on purpose, the same trust as `AGENTS.md`. `allowed-tools` is shown but never widens permissions: every tool keeps its risk class and approvals. Scripts inside a skill run only if the model calls `shell_run`/`shell_read` with them and the user approves; note that the sandbox denies the Little Helper data folder (secret deny-list), so a skill script must be copied out by the model or run from the project skills folder — a known limit recorded in tasks.

No skills → no block, so prompts of users without skills are unchanged.

### 7. API

| Route | Does |
|---|---|
| `GET /v1/skills[?workspace=]` | `{skills, problems, sources}`; sources = the three aliases (exists, number of skills found) and the default repository |
| `POST /v1/skills` | `{source, only?, force?}` → 201 `{installed, skipped}`; 400 bad source, 404 missing folder, 502 git failure |
| `GET /v1/skills/{name}[?workspace=]` | `{skill, body, file_list, metadata}` |
| `DELETE /v1/skills/{name}` | removes an installed skill |

Feature `skills` in `/v1/health` (an older service lacks it → «lh service update»).

## Risks

- A skill can instruct the model to do harmful things. Mitigation: the user chooses sources; approvals stay as they are; skills cannot grant tools.
- Large repositories: shallow clone, depth-limited search, size limits; the CLI waits up to 5 minutes.
