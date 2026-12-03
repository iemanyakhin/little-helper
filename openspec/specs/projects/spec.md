# projects Specification

## Purpose
Projects as folders with a `.lh/project.yaml` manifest: creating, adopting, renaming, opening and removing them, the projects root, the registry, and project tools.

## Requirements

### Requirement: Project manifest
A workspace project SHALL be a folder with `.lh/project.yaml` holding `version` (1), `id`, `name`, `template` (optional), `created` (RFC 3339), `memory.scope` (`project:<id>`), `policy` (`privacy`: `normal` or `local-only`; `default_model`: `auto` or a model address) and `skills`. A manifest with a newer version, another scope than `project:<id>`, an invalid id or an empty name SHALL be refused as invalid.

#### Scenario: Manifest round trip
- **WHEN** a manifest for id `abc` named «Аналитика» from template `documents` with skill `pdf` is written and read back
- **THEN** the read manifest equals the written one and the file contains `scope: project:abc`

#### Scenario: Manifest validation
- **WHEN** a manifest has scope `user`, or id `a/b`, or version 9
- **THEN** it is refused

### Requirement: Create a project
`POST /v1/workspaces {name, template?, location?, folder?, variables?, approve_post_create?}` SHALL create `<location or projects.root>/<folder>` from the template (default `general`) with `AGENTS.md` and `.lh/` (`project.yaml`, `.gitignore`, empty `memory/facts.jsonl` and `entities.jsonl`), make `git init` and a first commit when git is installed, add the seed facts to the project scope, register it and answer 201 with the project, files, commit flag and pending post-create commands.

#### Scenario: Create from each built-in template
- **WHEN** a project «Аналитика продаж Q4» is created from each of `general`, `code`, `documents` and `research` in a temp folder
- **THEN** each has `AGENTS.md` naming the project with no template syntax left, the manifest with its template, skills and scope, every `.lh/` file, and a clean git status after the first commit

### Requirement: Create target checks
A create target that exists and is not an empty folder SHALL be `conflict`; a target inside the Little Helper data, config or cache directory SHALL be `invalid_request`; a failed create SHALL leave no files behind.

#### Scenario: Create refuses a non-empty folder
- **WHEN** the target folder already holds a user file
- **THEN** the create is refused with `conflict` and the file is unchanged

#### Scenario: Failed create leaves nothing
- **WHEN** rendering a template file fails half-way
- **THEN** the target folder does not exist afterwards

#### Scenario: Create through the API
- **WHEN** `POST /v1/workspaces {name: "Отчёт", template: "documents", location: <temp>}` is sent
- **THEN** the answer is 201 with `status: ok`, `memory_scope: project:<id>`, `committed: true`, the folder has `inbox/` and `out/`, the seed fact is in memory with scope `project:<id>`, and `GET /v1/workspaces` lists it

### Requirement: Projects root setting
The setting `projects.root` (default `~/Projects`) SHALL be the parent of new projects when a request has no `location`. A template's suggested location SHALL only be reported (`GET /v1/templates`), never applied by the daemon.

#### Scenario: Default location from the setting
- **WHEN** `projects.root` is set to a temp folder and a `documents` project is created without `location`
- **THEN** the project folder is inside that temp folder, not in the template's suggested location

### Requirement: Adopt an existing folder
`POST /v1/workspaces/adopt {path, name?}` SHALL answer with a plan (name, git repository or not, whether a manifest exists, the `.lh/` files to create, the number of facts to import) and write nothing. With `confirm: true` it SHALL create only the missing `.lh/` files without overwriting any file, register the folder and answer 201; it SHALL never create `AGENTS.md`, run git or change an existing file. A path or manifest id already registered SHALL be `conflict`; a missing folder `not_found`.

#### Scenario: Adopt existing repo without modifying files
- **WHEN** a git repository with `AGENTS.md` and `src/main.rs` is planned and then adopted
- **THEN** planning writes nothing, after adopting every existing file is byte-identical and the only new files are under `.lh/`, and adopting again finds the manifest with the same id and nothing to write

#### Scenario: Adopt plan then confirm through the API
- **WHEN** a folder is posted to `/v1/workspaces/adopt` without and then with `confirm: true`, then again
- **THEN** the first answer lists the `.lh/` files and the folder is unchanged, the second registers the project (201), the third is `conflict`

### Requirement: Adopt restores project memory
Adopting a folder with `.lh/project.yaml` SHALL keep its id, and confirming SHALL import the facts of `.lh/memory/facts.jsonl` in the project's scope that memory does not have.

#### Scenario: Cloned project restores its memory
- **WHEN** a project with one exported project fact is removed from the registry, its fact erased from memory, and the folder adopted again
- **THEN** the plan says one fact to import, the project keeps its id, and after confirming the fact is back in memory with the project scope

### Requirement: Registry follows the manifest
`GET /v1/workspaces` and `GET /v1/workspaces/{id}` SHALL re-read each manifest: a changed name SHALL update the registry; a missing folder or manifest SHALL show `status: missing`; a manifest with another id SHALL show `status: mismatch`. `{id}` SHALL also accept the exact project name (case-insensitive).

#### Scenario: Registry vs project.yaml consistency
- **WHEN** a registered project's manifest name is edited by hand, then its manifest is replaced with one of another id, then its folder is deleted
- **THEN** the list shows the new name with `ok`, then `mismatch`, then `missing`

### Requirement: Rename, open and remove
`PATCH /v1/workspaces/{id} {name}` SHALL rewrite only the name in `.lh/project.yaml`, then the registry. `DELETE /v1/workspaces/{id}` SHALL remove the project from the registry and never delete files. `POST /v1/workspaces/{id}/open` SHALL record `last_opened_at`; the list SHALL be ordered by last opened, then newest. Changes SHALL be announced on `GET /v1/workspaces/events` as SSE `workspace {kind, id}`.

#### Scenario: Rename touches only the manifest
- **WHEN** a project is renamed through the API
- **THEN** the registry and `.lh/project.yaml` have the new name and every other file is unchanged

#### Scenario: Remove keeps the files
- **WHEN** a project is removed from the registry
- **THEN** it is not listed, its folder and files still exist, and an SSE `workspace` event with kind `removed` was sent

### Requirement: Post-create approval
Post-create commands SHALL run only when the create request has `approve_post_create: true` or after `POST /v1/workspaces/{id}/post-create {approve: true}`; otherwise they SHALL be stored as pending and listed in the project detail. `{approve: false}` SHALL drop them. Only allowlisted programs SHALL run (see project-templates), in the project folder, in order, stopping at the first failure.

#### Scenario: Post-create requires approval
- **WHEN** a project is created from a template whose post-create is `git status`
- **THEN** the command did not run and is pending; after `post-create {approve: true}` it ran with `ok: true` and nothing is pending

### Requirement: Project tools
The model SHALL have `project_list` (risk read: id, name, path, template, status) and `project_create {name, template?, location?, variables?}` (risk write): the approval details SHALL show the name, the template, the target folder and the post-create commands, and an approved call SHALL create the project and run those commands. An invalid request (unknown template, missing variable, occupied folder) SHALL fail before the user is asked.

#### Scenario: Tools gating
- **WHEN** the model calls `project_create {name: "Отчёт", template: "documents"}` and the user denies it, then calls it again and the user allows it, then calls `project_list`
- **THEN** the first call creates nothing, the approval details name «Отчёт», `documents` and the folder, the second call creates the project, and `project_list` returns it
