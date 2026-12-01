# file-tools Specification

## Purpose
Lets the agent work with the user's files inside folders the user chose, while secrets stay out of reach.

## Requirements

### Requirement: Root folders
File tools SHALL only access paths inside the folders listed in `tools.fs.roots` (`settings.yaml`; default: `~/Documents`, `~/Desktop`, `~/Downloads`, `~/Projects` that exist). Paths SHALL be resolved to absolute canonical form, following symlinks, before the check; `..` and symlinks leading outside the roots SHALL be refused with an error naming the allowed roots.

#### Scenario: Escape via symlink
- **WHEN** a root contains a symlink to `/etc` and the model reads `<root>/link/hosts`
- **THEN** the tool returns an error saying the path is outside the allowed roots

#### Scenario: Relative path
- **WHEN** the model passes a relative path
- **THEN** it is resolved against the first root and the result states the absolute path used

### Requirement: Secret deny-list
Regardless of roots, file tools SHALL refuse paths matching a fixed deny-list: `~/.ssh`, `~/.gnupg`, `~/.aws`, `~/.config/gh`, `~/.codex`, `~/.lor`, `~/Library/Keychains`, the Little Helper data and config directories, and files named `.env`, `.env.*`, `*.pem`, `*.key`, `id_rsa*`, `id_ed25519*`, `.netrc`, `.npmrc`, `.pypirc`, `credentials.json`.

#### Scenario: Reading a key file inside a root
- **WHEN** `~/Projects/app/.env` is inside a root and the model reads it
- **THEN** the tool refuses with "protected file"

### Requirement: Read, list and search
`fs_read` (risk `read`, untrusted output) SHALL return text with line numbers for a path and optional line range, refusing binary files and reading at most 2 000 lines per call. `fs_list` (risk `read`) SHALL list a directory (name, kind, size, modification time), at most 500 entries, respecting `.gitignore`. `fs_search` (risk `read`, untrusted output) SHALL search file contents under a path with a regular expression, respecting `.gitignore`, returning at most 200 matches as `path:line: text`.

#### Scenario: Binary file
- **WHEN** the model reads a PNG file
- **THEN** the tool returns an error saying the file is binary

#### Scenario: Search
- **WHEN** the model searches for `TODO` under a root with two matching files
- **THEN** the result lists both matches with path and line number

### Requirement: Write and edit
`fs_write` (risk `write`) SHALL create or replace a text file; `fs_edit` (risk `write`) SHALL replace an exact text fragment that occurs exactly once in a file (error if absent or ambiguous). The approval request SHALL include a unified diff of the change (for new files, the content preview), limited to 200 lines. Writes SHALL be atomic (temp file + rename) and keep the previous version in the Little Helper cache for 7 days, with its path reported in the result.

#### Scenario: Ambiguous edit
- **WHEN** the fragment to replace occurs twice in the file
- **THEN** the tool returns an error asking for a longer, unique fragment and the file is unchanged

#### Scenario: Approval shows diff
- **WHEN** the model calls `fs_edit`
- **THEN** the `approval_requested` event contains a unified diff of the change

#### Scenario: Previous version kept
- **WHEN** an approved `fs_write` replaces an existing file
- **THEN** the result names the backup path and the backup holds the old content
