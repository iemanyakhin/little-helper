# project-templates Specification

## Purpose
Project templates: the template format and variables, post-create commands, template sources, built-in templates, and saving a project as a template.

## Requirements

### Requirement: Template format
A template SHALL be a folder with `template.yaml` (`name` of lowercase letters, digits, `-`, `_`; `description`; `variables` with `name`, optional `prompt` and `default`; `files`, default `./files`; optional `render` globs; `skills`; optional `memory_seed`, `policy`, `suggested_location`; `post_create`). Template paths SHALL stay inside the project and outside `.lh/` and `.git/`, also after rendering.

#### Scenario: Template paths stay inside
- **WHEN** a template path is `../x`, `/etc/x`, `.lh/project.yaml` or `.git/config`, or a templated path renders to `../evil`
- **THEN** the template or the render is refused

### Requirement: Template variables
Text files SHALL be rendered with minijinja with strict undefined variables. A variable SHALL take the given value, else its default; a variable without either, an undeclared variable or a redeclared built-in (`project_name`, `project_id`, `created`, `year`, `template`) SHALL be refused before any file is written.

#### Scenario: Variables rendering
- **WHEN** a template with variables `client` (no default) and `license` (default MIT), a rendered `README.md`, an unrendered `raw.txt` and a templated path `{{ project_name }}/notes.md` is rendered for «Q4» without `client`, with an unknown variable, and with `client=ACME`
- **THEN** the first two are refused naming the variable, the third gives `# Q4 for ACME (MIT)`, `raw.txt` unchanged and `Q4/notes.md`

### Requirement: Post-create commands
`post_create` entries SHALL be single commands without shell syntax whose program is one of `git`, `openspec`, `cargo`, `npm`, `uv`, `make`; a template with any other entry SHALL be refused at load. They SHALL run only after approval (see projects, "Post-create approval"), in the project folder, in order, stopping at the first failure, each checked again before it runs.

#### Scenario: Post-create commands are allowlisted
- **WHEN** a template lists `curl https://x`, or a command uses `&&`, `|`, `$X` or an unclosed quote
- **THEN** it is refused, and `openspec init --tools 'codex,claude'` splits into four arguments

### Requirement: Template sources
A template SHALL be resolved from a git URL (shallow clone into the cache, no hooks, nothing run), a folder path, a built-in name or a saved name, in that order. Built-ins SHALL be embedded in the binary. An unknown name SHALL be `not_found` listing the built-ins. `GET /v1/templates` SHALL list built-ins then saved templates with name, source, description, variables, skills, post-create commands and suggested location, plus `projects_root`; `GET /v1/templates/{name}` SHALL add the file list.

#### Scenario: Git template is cloned and loaded
- **WHEN** a template is resolved twice from a local git repository URL whose post-create is `git status`
- **THEN** it loads with source `git` and the command listed (not run), and the cache holds one clone

#### Scenario: Templates API lists built-ins
- **WHEN** `GET /v1/templates` and `GET /v1/templates/documents` are called
- **THEN** the list starts with `general`, `code`, `documents`, `research`, `documents` suggests `~/Documents/Little Helper`, and its detail lists `inbox/.gitkeep`

### Requirement: Built-in templates
Little Helper SHALL ship `general` (README, AGENTS.md), `code` (AGENTS.md with the OpenSpec workflow for Codex, `CLAUDE.md` importing it, `openspec/config.yaml`, `openspec/specs/`, `openspec/changes/archive/`, README, `.gitignore`; skill `openspec`; post-create `openspec init --tools codex,claude --no-animation`), `documents` and `research`; `code`, `documents` and `research` SHALL seed one project fact.

#### Scenario: Built-ins load and declare their parts
- **WHEN** the built-in templates are loaded
- **THEN** there are four, `code` has the OpenSpec files, `CLAUDE.md` and the `openspec` post-create, `documents` has `inbox/` and `out/`, a suggested location and one seed fact, `research` has `sources/`, `notes/` and `report.md`

### Requirement: Documents and research templates
`documents` SHALL have `inbox/`, `out/`, a README for the user and AGENTS.md with citation rules, skills docx, xlsx, pdf; `research` SHALL have `sources/`, `notes/` and `report.md`; both SHALL suggest `~/Documents/Little Helper`.

#### Scenario: Documents project from the template
- **WHEN** a project is created from `documents`
- **THEN** it has `inbox/` and `out/`, and its seed fact names them

### Requirement: Save a project as a template
`POST /v1/templates {workspace_id, name, description?}` SHALL save the project's files (tracked ones in a repository) without `.lh/` and `.git/` as a saved template, replacing the project name and id in `AGENTS.md` and `README.md` by template variables when those files have no template syntax, keeping skills and policy. A built-in or existing name SHALL be `conflict`.

#### Scenario: Save a project as a template
- **WHEN** a `documents` project «Отчёт Q4» is saved as `my-docs`, saved again, saved as `general`, and a project «Отчёт Q1» is created from `my-docs`
- **THEN** the template has `inbox/.gitkeep` and no `.lh/` file, its AGENTS.md uses `{{ project_name }}`, it is listed, the second and third saves are `conflict`, and the new project's AGENTS.md names «Отчёт Q1» only
