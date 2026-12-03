## 1. Crate lh-skills

- [x] 1.1 `lib.rs`: frontmatter parse/validate, `Skill::load` (bounded walk, no symlinks, scripts flag, warnings, origin), `find`/`scan`, `Library` (list, get, install via temp folder, remove); tests `parse_frontmatter_and_body`, `parse_rejects_bad_skills` (scenario «Invalid skills are rejected with a reason»), `names`, `load_lists_files_without_symlinks_and_flags_scripts` («Symlinks and skipped folders are not part of a skill»), `find_nested_skills_like_hermes_and_agents_folders`, `install_conflict_force_and_remove`
- [x] 1.2 `source.rs`: `Source::parse` (aliases, `~/`, git URLs, `github:`, `#folder`, tree URLs, refuses http/relative/`..`), `import` (folder or shallow clone, origin with commit, `only`, duplicates, temp clone removed); tests `parse_sources` («Import sources are parsed»), `import_from_a_claude_folder_with_only_and_duplicates` («Duplicates and only»), `import_from_a_local_git_repository` («Import from a git repository»)
- [x] 1.3 `lh-platform::paths::skill_sources` (claude, codex, hermes, installed)

## 2. Daemon

- [x] 2.1 `lh-proto::skills` wire types; feature `skills` in `compat::FEATURES`
- [x] 2.2 `lhd::skills`: catalog with project skills (`.lh/skills/`), sources, import (blocking task), remove, prompt block; test `prompt_block_is_bounded`
- [x] 2.3 `skills_api.rs` (`/v1/skills`, `/v1/skills/{name}`); test `import_list_show_and_remove_through_the_api` (scenarios «Import skills from a folder of another agent», «Errors of the skills API»)
- [x] 2.4 Tool `skill_read` and the «Skills» block of the system prompt (`threads.rs`); tests `skills_in_the_system_prompt_and_skill_read`, `project_skill_overrides_the_installed_one_in_its_project`

## 3. CLI

- [x] 3.1 `lh skills list|add|rm|show`; test `skills_cli_round_trip`

## 4. Desktop

- [x] 4.1 Tauri commands `skills_list`, `skills_import`, `skill_remove` (`apps/desktop/src-tauri/src/core/extensions.rs`, `extensions_cmd.rs`); Rust test `extensions_commands_against_the_daemon`
- [x] 4.2 «Расширения» screen (`#/extensions`, Extended sidebar, ⌘K), «Навыки» section; Vitest «Skills section», WebKit e2e `extensions.spec.ts` with axe in both themes

## 5. Checks and live check

- [x] 5.1 fmt, clippy -D warnings, `cargo test --workspace`, `openspec validate --all --strict`
- [x] 5.2 Live check (user, after `lh service update`): `lh skills list` shows sources `claude` (~/.claude/skills) and `codex`; `lh skills add codex` installs `export-to-lor`; `lh skills add github:iemanyakhin/little-helper-skills/.agents/skills` installs the four skills with a commit; in `lh chat` ask «проведи еженедельный обзор» and check that the model calls `skill_read weekly-review-coach`; `lh skills rm export-to-lor`
  - Result (2026-12-03, user, checklist §6): `lh skills add github:iemanyakhin/little-helper-skills` → `lh skills list` shows 4 skills; Extended → «Расширения» lists them.
- [x] 5.3 Follow-up: skill scripts live in the data folder, which the shell sandbox denies (secret deny-list); resolved by fix-known-issues-2026-12 (read-only `<data>/skills` as a sandbox read exception)

Open after archive (2026-12-03, see docs/acceptance/checklist-2026-12-03.md «Открыто после архивации»): 5.2 remainder: sources `claude`/`codex` (`lh skills add codex`), the model calling `skill_read` in chat, `lh skills rm` not checked separately.
