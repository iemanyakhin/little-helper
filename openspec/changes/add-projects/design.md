## Context

Concept §5.5: a project is a folder (git) + `.lh/project.yaml` + `.lh/memory/` + `AGENTS.md`; §5.4: project memory lives in the project's repository, private files optionally age-encrypted; scopes `user ⊃ project ⊃ thread`, a project fact never leaks into another project. Existing pieces: task projects (outcomes) with `/v1/projects` and `lh projects` (`add-tasks-lists`), `threads.project_id` → task project (`add-composer-context`, whose design reserved the column for Ф4), the deterministic memory export of `add-git-backup` (`lh_memory::export`), and the memory `scope` field that only ever held `user`.

## Decisions

### 1. Names: «Проект» = workspace project, `/v1/workspaces`

`/v1/projects` and `lh projects` have served task projects since `add-tasks-lists`; the desktop app, the CLI, the brief, the weekly review and goals use them. Renaming them would break every client for no user-visible gain. So the new entity is a **workspace project** in code and API (`/v1/workspaces`, `lh_proto::workspaces`, table `workspaces`), while the user sees:

- «Проекты» (sidebar, `lh project …`, tools `project_list`/`project_create`) for workspace projects, as in the concept (`lh new --template code my-app`);
- «Результаты» for task projects where both appear together (the project page, the thread picker); the GTD lists keep «Проекты» in their own screens (concept §5.12 table: `gtd_project`).

`lh project` (singular) is the workspace CLI; `lh projects` (plural, existing) stays the outcome list. Both are documented in their help texts.

### 2. Registry vs `.lh/project.yaml`

The file is the source of truth (concept principle 2: files and git are the truth, databases are indexes). The registry row caches `name` and `path` and holds what is local to this machine (`last_opened_at`, pending post-create commands, links). On every list/show the daemon re-reads the manifest: a changed name updates the row (`updated`), a missing folder or manifest gives `status: missing`, a manifest with another id gives `status: mismatch` (the row is kept; the user removes it). Rename writes the file first, then the row. Remove deletes the row only.

Ids are UUIDv7 made by the daemon; adopting a folder that already has a manifest (a cloned project) keeps its id, so its memory scope stays the same on every machine. Registering the same path twice is `conflict`, and so is a second folder with an id already registered.

### 3. Where new projects go: `projects.root`

`projects.root` (default `~/Projects`, `~` expanded) is the parent of new projects; `location` in the request overrides it; the folder name comes from the project name (`/`, `:` → `-`, Cyrillic kept). The `documents` and `research` templates carry `suggested_location: ~/Documents/Little Helper`: the app pre-fills the location field with it and the CLI prints it in `lh template show`, but the daemon never applies a suggestion on its own — a request without `location` always goes to `projects.root`. Reason: the place where files are written must be predictable from settings and the request alone; non-technical users see the suggested folder in the dialog before anything is written.

The target must not exist or must be an empty folder; it must not be inside the Little Helper data, config or cache directories. A failed create removes what it wrote.

### 4. Create and adopt

Create: render the template (see `add-project-templates`), write files, `AGENTS.md` (a default one if the template has none), `.lh/project.yaml`, `.lh/.gitignore`, empty `.lh/memory/{facts,entities}.jsonl`; then `git init` and one commit «Little Helper: проект «…» по шаблону …» (user's git identity if configured, otherwise `Little Helper <little-helper@localhost>`; hooks and signing off). Without git installed the project is created without a repository. Template seed facts become project facts. Post-create commands are never run by create unless the request says `approve_post_create` (the caller showed them); otherwise they are stored as pending and shown on the project page with «Выполнить»/«Отменить».

Adopt is two-step: `POST /v1/workspaces/adopt {path}` returns the plan (name, whether it is a git repo, whether a manifest exists, the files to create, the number of facts to import) and writes nothing; the same request with `confirm: true` creates only the missing `.lh/` files with `create_new` (an existing file is never overwritten), imports `.lh/memory/facts.jsonl` facts of the project's scope that memory does not have, and registers the folder. Adopt never writes `AGENTS.md`, never runs git.

### 5. Project memory scope

- `lh-memory`: `NewFact.scope` (validated: `user` or `project:<id>`), `Filter.scopes`, and `supersede` keeps the old fact's scope (an edit never moves a fact between scopes). Both engines (SQLite, Relate) already store `scope`.
- Writing: `POST /v1/memory/facts {scope}`; the tool `memory_remember` gets `scope: user|project` (default `user`; `project` needs a thread linked to a project and is refused otherwise); the approval card names the project. Extraction candidates stay `user` for now (follow-up).
- Export: after memory changes (debounce 2 s, a `watch` counter bumped by every write, separate from the user backup's notify) and on `POST /v1/workspaces/{id}/memory/export`, every registered project whose folder exists gets `.lh/memory/facts.jsonl` and `entities.jsonl` written by `lh_memory::export::export(facts_of_scope, include_private = false)` — byte-identical for the same facts, so git diffs are stable. Files are replaced only when their content changes. Little Helper does not commit them: the project's repository belongs to the user (the user's own memory repo keeps auto-commits). Private facts are never written to the project folder; `.lh/.gitignore` lists `memory/private/` for a later age-encrypted file (follow-up, needs a key story).
- The user's memory backup (`add-git-backup`) still exports every fact, project facts included: restoring the user's backup must not lose project facts, and the user's memory repo is private.
- Retrieval: `Memory::context(query, local, budget, project_scope)` keeps facts of the user scope and of the thread's project scope only, pinned first, then project facts ranked before user facts (each group in search order) within the budget. A thread without a project sees only the user scope — a project's facts never reach a model call of another project or of an unlinked thread. `memory_search` applies the same filter.

### 6. A thread's project

`threads.workspace_id` (migration 14, `ON DELETE SET NULL`) links a thread directly; `link-task-projects` adds the link through an outcome. The *effective* workspace of a thread is its own `workspace_id`, else the workspace of its outcome. `ToolCtx.workspace_id` carries it to tools.

### 7. API

| Route | Does |
|---|---|
| `GET /v1/workspaces` | list (last opened first, then newest), statuses refreshed |
| `POST /v1/workspaces {name, template?, location?, folder?, variables?, approve_post_create?}` | create → 201 `CreatedWorkspace` |
| `POST /v1/workspaces/adopt {path, name?, confirm?}` | plan (200, nothing written) / adopt (201) |
| `GET /v1/workspaces/{id}` | `WorkspaceDetail` |
| `PATCH /v1/workspaces/{id} {name}` | rename (manifest, then registry) |
| `DELETE /v1/workspaces/{id}` | remove from the registry (files untouched) |
| `POST /v1/workspaces/{id}/open` | `last_opened_at = now`; the client opens Finder/Terminal/editor itself |
| `POST /v1/workspaces/{id}/post-create {approve}` | run (or drop) pending commands |
| `POST /v1/workspaces/{id}/memory/export` | write `.lh/memory/` now |
| `GET /v1/workspaces/events` | SSE `workspace {kind: created|updated|removed, id}` |

`{id}` also accepts the exact project name (case-insensitive) for the CLI. Errors: `invalid_request`, `not_found`, `conflict` (`{error:{code,message}}`).

### 8. Tools

`project_list` (read): id, name, path, template, status. `project_create {name, template?, location?, variables?}` (write): `prepare` resolves the template and renders the plan — the approval card shows the name, template, target folder and the post-create commands («после создания выполнятся: …»), so approving the call approves them; the call runs them. Not module-scoped (projects are core, like memory).

### 9. Desktop

«Проекты» in the sidebar between «Цели» and «Память» (ui-research §2: one item per area). List: cards with name, template, path, git state badge, last opened. Project page: overview (path, template, git branch/clean/remote), «Открыть в Finder / Терминале / VS Code» (one Tauri command `workspace_open {id, target}`: the path is taken from the daemon's registry, never from the page, and the program comes from `lh_platform::open::command(target, path)` — macOS `open`, `open -a Terminal`, `open -a "Visual Studio Code"`; Linux `xdg-open`, `x-terminal-emulator`, `code`; no generic shell or opener plugin), memory facts of the project, linked outcomes with open actions, goals, threads, pending post-create commands. Dialogs: «Новый проект» (template cards with description, name, location pre-filled from the template suggestion or `projects.root`, variables with prompts and defaults, post-create commands shown with a checkbox «выполнить после создания» off by default) and «Добавить папку» (a path input: the Tauri dialog plugin is not in the app and adding it is not worth a new native dependency for one field; shows the plan, «Добавить» confirms).

## Risks / Trade-offs

- A user editing `project.yaml` by hand to another id makes `mismatch`; we show it rather than guess.
- Memory export writes into user folders; it only ever touches `.lh/memory/{facts,entities}.jsonl` of registered projects whose manifest id matches.
- `local-only` privacy is stored but enforced only when model routing lands (Ф2 policy work); the project page shows it.
