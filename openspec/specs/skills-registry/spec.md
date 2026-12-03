# skills-registry Specification

## Purpose
Skills (SKILL.md folders) the agent can use: their format, installed and project skills, import from local and Git sources, use in the agent loop, and the skills API.

## Requirements

### Requirement: Skill format
A skill SHALL be a folder with a `SKILL.md` whose YAML frontmatter has `name` (1–64 lowercase letters, digits and single hyphens, no hyphen at either end) and a non-empty `description` (≤ 1024 characters). `license`, `compatibility`, `allowed-tools` (string or list) and `metadata` SHALL be read when present; other fields SHALL be kept as metadata.

#### Scenario: Parse frontmatter and body
- **WHEN** a `SKILL.md` with name, description, license, `allowed-tools: Bash Read`, `version` and `metadata` is parsed
- **THEN** the name, the tool list `Bash`, `Read`, the license and the body are returned, and `version` and `metadata.author` are in the metadata

#### Scenario: Invalid skills are rejected with a reason
- **WHEN** a `SKILL.md` has no frontmatter, no closing line, no name, an invalid name, no description or invalid YAML
- **THEN** each is refused with a message naming the problem

### Requirement: Skill folder contents
Reading a skill SHALL list its files without following or listing symlinks, skip `.git`, `node_modules`, `__pycache__`, `.venv` and `target`, flag scripts, and refuse skills over 500 files, 20 MiB or a `SKILL.md` over 256 KiB.

#### Scenario: Symlinks and skipped folders are not part of a skill
- **WHEN** a skill folder holds `scripts/run.py`, a `.git` folder and a symlink to `/etc/hosts`
- **THEN** its files are `SKILL.md` and `scripts/run.py`, it is flagged as having scripts, and reading the symlink or `../` paths fails

### Requirement: Installed skills
Installed skills SHALL be folders `<data>/skills/<name>/`. Installing SHALL copy the skill through a temporary folder, write `.lh-origin.json` (source without credentials, kind, git commit, path in the source, time), refuse an installed name unless forced, and replace it only after the copy succeeded. Removing SHALL delete only that folder and refuse invalid names.

#### Scenario: Install, conflict, force and remove
- **WHEN** a skill is installed, installed again without force, changed and installed with force, then removed
- **THEN** the first install records the origin, the second is a conflict, the forced one replaces the description, and after removal the skill is not found

### Requirement: Import sources
`POST /v1/skills {source, only?, force?}` SHALL import from an absolute folder (one skill or a tree searched up to 5 levels, such as `.agents/skills/<name>` or Hermes `<category>/<name>`), the aliases `claude`, `codex` and `hermes`, or a git repository cloned shallowly into a temporary folder that is removed afterwards. `http://` and relative paths SHALL be refused.

#### Scenario: Import from a git repository
- **WHEN** a git repository with `.agents/skills/coach/SKILL.md` is imported by URL
- **THEN** `coach` is installed with kind `git`, the 40-character commit and path `.agents/skills/coach`, and no temporary clone is left

### Requirement: Git source forms
Git sources SHALL be `https://`, `ssh://`, `git@` or `file://` URLs, `github:owner/repo[/folder]`, `URL#folder` or GitHub `tree` URLs; credentials SHALL never be stored or shown.

#### Scenario: Import sources are parsed
- **WHEN** `claude`, `~/sk`, `github:owner/repo/.agents/skills`, a GitHub tree URL, `git@…#a` and a URL with credentials are parsed
- **THEN** each becomes the folder or repository and folder expected, empty, relative, `http://`, incomplete `github:` and `#../` sources are refused, and the credentials never appear in the display

### Requirement: Import report
An import SHALL answer 201 with the installed skills and the skipped ones with reasons: invalid folder, duplicate name in the source, already installed, or a name requested by `only` that the source lacks.

#### Scenario: Import skills from a folder of another agent
- **WHEN** a folder with two valid skills (one nested, one with scripts) and one broken folder is imported through the API, listed, shown, imported again with `only` without and with `force`, and a skill is removed
- **THEN** both are installed, the broken folder is skipped with its path, the list shows scripts, scope `user` and origin `folder`, the second import skips with «already installed», the forced one replaces it, and the removed skill answers 404

#### Scenario: Duplicates and only
- **WHEN** a source holds two skills with the same name and an import asks `only` for a missing name
- **THEN** the second is skipped as coming later and the missing name is reported

### Requirement: Project skills
Skills in `<project>/.lh/skills/` SHALL be offered in threads linked to that project and in `GET /v1/skills?workspace=<id>` with scope `project`, replacing an installed skill with the same name there and nowhere else.

#### Scenario: A project skill wins inside its project
- **WHEN** an installed and a project skill share a name and a thread linked to the project asks the model
- **THEN** the project list shows only the project one, the plain list the installed one, the system prompt has the project description and `skill_read` returns the project body

### Requirement: Skills in the agent loop
When skills exist, the system prompt SHALL list them as `- name: description` (≤ 60 skills, descriptions collapsed to ≤ 300 characters, then a count of the rest) with the instruction to call `skill_read`. The read tool `skill_read {name, file?}` SHALL return the folder, file list and body, or one listed file (≤ 256 KiB); unknown names and paths outside the skill SHALL be error results. Skills SHALL NOT change any tool's risk class or approvals.

#### Scenario: The model sees skill names and loads a skill
- **WHEN** a skill with a reference file is installed and the model calls `skill_read` for the skill, for the file, for `../../lh.db` and for an unknown name
- **THEN** the prompt lists the skill, the first two calls return the body with the file list and the file, and the last two are error results

#### Scenario: The prompt block is bounded
- **WHEN** 70 skills with long descriptions exist
- **THEN** 60 are listed, each line is short, and «and 10 more» follows

### Requirement: Skills API
The daemon SHALL serve `GET /v1/skills` (skills, problem folders, import sources with availability and counts plus the default repository), `GET /v1/skills/{name}`, `POST /v1/skills` and `DELETE /v1/skills/{name}`, and list the feature `skills` in `/v1/health`. Errors SHALL use `{error:{code,message}}`: 400 invalid, 404 not found, 409 conflict, 502 git failure.

#### Scenario: Errors of the skills API
- **WHEN** an import names a relative folder or a missing folder
- **THEN** the answers are 400 `invalid_request` and 404 `not_found`
