## Why

Concept §5.5 and the Ф4 plan (`add-project-templates`, `add-template-code-openspec`, `add-template-documents`): projects are made from templates — a git repository or a folder with `template.yaml`, variables, files rendered with minijinja, optional post-create commands — with built-ins `general`, `code` (+ OpenSpec), `documents` (`inbox/`, `out/`) and `research`, and `lh template save` to turn a project into a template. Templates are shared through git repositories, so a template from a URL must never run anything without the user's approval.

## What Changes

- **Template format** `template.yaml`: `name`, `description`, `variables` (`name`, `prompt`, `default`), `files` (default `./files`), `render` (globs; default every UTF-8 file), `skills`, `memory_seed` (`- fact` lines), `policy`, `suggested_location`, `post_create` (one plain command per line; programs allowlisted: `git`, `openspec`, `cargo`, `npm`, `uv`, `make`; no shell syntax). Rendering: minijinja, strict undefined, bounded fuel; paths may be templated but must stay inside the project and outside `.lh/` and `.git/`. Built-in variables `project_name`, `project_id`, `created`, `year`, `template`.
- **Sources**: built-in names (embedded at build time from `templates/`), saved templates (`<data>/templates/<name>/`), a folder path (`/…`, `~/…`, `./…`), a git URL (shallow clone into `<cache>/templates/<hash>/`, no hooks, nothing executed). Limits: 2000 files, 50 MB.
- **Built-ins** (this change also covers `add-template-code-openspec` and `add-template-documents` of the plan): `general` (README, AGENTS.md); `code` (AGENTS.md for Codex with the OpenSpec workflow, `CLAUDE.md` importing it for Claude Code, `openspec/config.yaml` + `specs/` + `changes/archive/`, README, `.gitignore`, LICENSE note; variables `description`, `language` = Rust, `license` = MIT; skill `openspec`; post-create `openspec init --tools codex,claude --no-animation`, pending until approved); `documents` (`inbox/`, `out/`, README for the user, AGENTS.md with the source-citation rules, skills docx/xlsx/pdf referenced — office reading is wave 2; suggested location `~/Documents/Little Helper`); `research` (`sources/`, `notes/`, `report.md`, citation rules). Each non-general built-in seeds one project fact.
- **API** `GET /v1/templates` (with `projects_root`), `GET /v1/templates/{name}` (files listed), `POST /v1/templates {workspace_id, name, description?}` (save).
- **CLI** `lh template list|show <t>|save <project> --name <n>`.

## Capabilities

### New Capabilities
- `project-templates`: format, rendering, sources, built-ins, post-create allowlist, save, API.
- `cli-templates`: `lh template …`.

### Modified Capabilities
None.

## Impact

`crates/lh-projects/src/{template,sources}.rs`, `crates/lh-projects/build.rs`, `templates/`, `crates/lhd/src/workspaces_api.rs` (templates routes), `crates/lh-cli/src/project.rs`. New dependency `minijinja` 3 (no default features; builtins, serde, std_collections, fuel).
