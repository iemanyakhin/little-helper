## Why

Phase 4 (concept §5.5, feature table «Проекты», scenario 1 «Сделай проект … по шаблону Документы»): the user works on things that live in folders — a codebase, a set of documents, a research — and wants the assistant to know which folder a conversation is about, what the rules of that project are (`AGENTS.md`) and what it learned about it, without those facts leaking into other projects. Today Little Helper has only task projects (outcomes, `add-tasks-lists`) and one memory scope (`user`).

## What Changes

- **New crate `lh-projects`** (files only): `.lh/project.yaml` (version, id, name, template, created, memory scope `project:<id>`, policy `privacy`/`default_model`, skills), create from a template (render, write `.lh/` and `AGENTS.md`, `git init` + first commit), adopt an existing folder (plan first, then create only missing `.lh/` files with `create_new`; never touches existing files, never commits), rename (rewrites only `project.yaml`), the project memory files, bounded `AGENTS.md` summary, git status.
- **Registry in `lh.db`** (migration `0014_workspaces.sql`): `workspaces (id, name, path UNIQUE, template, created_at, updated_at, last_opened_at, post_create)`; `.lh/project.yaml` is the source of truth: list/show re-read it, a different name updates the registry, a missing folder or manifest shows `missing`, another id shows `mismatch`. Removing from the registry never deletes files.
- **API `/v1/workspaces`** (task projects keep `/v1/projects`; see design §1): list, create (201), adopt (plan, then `confirm`), show (detail with git status, memory facts, `AGENTS.md` start), rename, remove, open (records `last_opened_at`), post-create approval, memory export, SSE `/v1/workspaces/events`.
- **Setting `projects.root`** (default `~/Projects`): parent folder of new projects; templates may *suggest* another location (documents, research: `~/Documents/Little Helper`), which the app pre-fills but the daemon never applies silently (design §3).
- **Project memory scope**: facts with scope `project:<id>` (memory API `scope`, tool `memory_remember {scope: project}` in a thread linked to a project); the daemon writes each project's non-private facts as the deterministic backup JSONL to `<project>/.lh/memory/` (debounced after memory changes, and on demand); private facts never go there (`.lh/.gitignore` reserves `memory/private/` for a later age-encrypted file). Adopting a folder that already has `.lh/memory/facts.jsonl` (a cloned project) imports its facts. Retrieval sees the user scope and the thread's project scope only, project facts first; other projects' facts never reach the model.
- **CLI** `lh project new|add|list|show|open|rename|rm`, alias `lh new --template <t> <name>` (concept §2).
- **Tools** `project_list` (read) and `project_create` (write, approval shows name, template, folder and post-create commands).
- **Desktop app**: «Проекты» in the sidebar, project list and page (overview, git, memory, outcomes/actions/goals, threads), «Новый проект» and «Добавить папку» dialogs, open in Finder/Terminal/VS Code.

Out of scope (wave 2 of Ф4): file index, office read, search UI; age encryption of private project facts; automatic commits of `.lh/memory/` (the user commits).

## Capabilities

### New Capabilities
- `projects`: project manifest, registry, create/adopt/rename/remove, `projects.root`, API and tools.
- `project-memory`: the `project:<id>` scope, `.lh/memory/` export and import, retrieval order.
- `cli-projects`: `lh project …` and `lh new`.
- `desktop-projects`: the «Проекты» screens of the desktop app.

### Modified Capabilities
None (memory retrieval keeps its rules for the user scope; the scope filter is added in `project-memory`).

## Impact

- New crate `crates/lh-projects`, `templates/` (see `add-project-templates`), `crates/lhd/src/workspaces.rs`, `workspaces_api.rs`, `store/workspaces.rs`, `tools/projects.rs`, migration 14; `lh-memory` (`NewFact.scope`, `Filter.scopes`, supersede keeps the scope); `lh-proto::workspaces`; `lh-cli/src/project.rs`; desktop UI and Tauri commands.
