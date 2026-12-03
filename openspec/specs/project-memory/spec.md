# project-memory Specification

## Purpose
Memory scoped to a project: project facts stored in the project's `.lh/memory/` files and the retrieval order between project and global memory.

## Requirements

### Requirement: Project memory scope
A fact SHALL have scope `user` or `project:<id>`. `POST /v1/memory/facts` SHALL accept `scope` (default `user`); `GET /v1/memory/facts?scope=` SHALL filter by it; an edit (supersede) SHALL keep the scope of the old fact. The tool `memory_remember` SHALL accept `scope: user|project`; `project` SHALL store the fact in the scope of the thread's project and be refused in a thread without a project.

#### Scenario: Remember in the project scope
- **WHEN** in a thread linked to project P the model calls `memory_remember {text, scope: project}` and the user allows it, and the fact is then edited
- **THEN** the fact and its new version have scope `project:<P>`; the same call in an unlinked thread fails without storing anything

### Requirement: Project memory files
The daemon SHALL write the non-private facts (current and past) of each registered project's scope to `<project>/.lh/memory/facts.jsonl` and `entities.jsonl` in the deterministic backup format, after memory changes (debounced) and on `POST /v1/workspaces/{id}/memory/export`, replacing a file only when its content changes. Private facts SHALL never be written into the project folder, and `.lh/.gitignore` SHALL list `memory/private/`.

#### Scenario: Project memory scope round trip and private excluded from git
- **WHEN** a project has a normal and a private fact, the user scope has a fact, and the memory is exported
- **THEN** `facts.jsonl` holds only the normal project fact, exporting again changes nothing, `git status` of the project shows only `.lh/memory/` changed, and the private text is in no file of the folder

### Requirement: Retrieval scope order
The memory block of a model call SHALL hold only facts of the user scope and of the thread's project scope (the thread's own project, else its outcome's project): pinned facts first, then the project's facts, then the user's, each in search order, within the token budget. A thread without a project SHALL get user facts only; `memory_search` SHALL apply the same scopes.

#### Scenario: Retrieval scope order
- **WHEN** the user scope, project A and project B each have a fact about «отчёт», and messages about the report are posted in a thread linked to A and in an unlinked thread
- **THEN** the first model call's memory block lists A's fact before the user's and has no B fact; the second has only the user fact
