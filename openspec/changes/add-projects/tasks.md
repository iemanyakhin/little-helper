## 1. Crate lh-projects

- [x] 1.1 `manifest.rs`: `.lh/project.yaml` (version, id, name, template, created, memory scope, policy, skills), validation; tests `manifest_round_trip`, `manifest_validation`
- [x] 1.2 `project.rs`: create (render, `.lh/`, AGENTS.md, git init + first commit, cleanup on failure), adopt plan/apply with `create_new`, rename, memory files, AGENTS.md summary, post-create runner; tests `create_from_each_builtin_template`, `create_refuses_a_non_empty_folder`, `failed_create_leaves_nothing`, `adopt_existing_repo_without_modifying_files`, `rename_touches_only_the_manifest`, `project_memory_round_trip_without_private_facts`, `agents_summary_is_bounded`, `post_create_runs_only_allowlisted_commands`
- [x] 1.3 `git.rs`: status (branch, clean, changed, remote redacted, last commit), init + commit with fallback identity, shallow clone, tracked files; tests `status_of_a_new_repo`, `remote_credentials_are_removed`

## 2. Memory scopes

- [x] 2.1 `lh-memory`: `NewFact.scope` (validated), `Filter.scopes`, supersede keeps the scope (both engines; contract test)
- [x] 2.2 `lhd::memory`: `context(…, project_scope)` with the scope order; `memory_search` filtered; memory API `scope`; `memory_remember {scope}`; watch counter for project export
- [x] 2.3 Tests `remember_in_the_project_scope`, `retrieval_scope_order`, `project_memory_scope_round_trip_and_private_excluded_from_git`

## 3. Registry and service

- [x] 3.1 Migration `0014_workspaces.sql` (`workspaces`, `workspace_outcomes`, `threads.workspace_id`); `store/workspaces.rs`
- [x] 3.2 Setting `projects.root` (default `~/Projects`)
- [x] 3.3 `workspaces.rs`: create (location checks, seed facts, pending post-create), adopt (plan/confirm, import facts), list/show with manifest refresh (ok/missing/mismatch), rename, remove, open, post-create, memory export (debounced task), SSE events
- [x] 3.4 API `workspaces_api.rs` (`/v1/workspaces*`); tests `create_through_the_api`, `default_location_from_the_setting`, `adopt_plan_then_confirm_through_the_api`, `cloned_project_restores_its_memory`, `registry_vs_project_yaml_consistency`, `rename_and_remove_keep_files` (scenarios «Rename touches only the manifest», «Remove keeps the files»), `post_create_requires_approval`, `project_memory_files_follow_memory_writes`; scenario «Documents project from the template» (add-project-templates) is covered by `create_through_the_api`

## 4. Tools

- [x] 4.1 `project_list`, `project_create` (approval shows name, template, folder, post-create); test `tools_gating`

## 5. CLI

- [x] 5.1 `lh project new|add|list|show|open|rename|rm|link|unlink`, `lh new --template`; tests `project_cli_round_trip`, `adopt_from_the_cli_needs_confirmation` («Show and remove keep files» is in the round trip)

## 6. Checks and live check

- [x] 6.1 fmt, clippy -D warnings, `cargo test --workspace`, `openspec validate --all --strict`
- [x] 6.2 Live check: create a test project from `documents` under a temp path (not ~/Projects) with a scratch daemon, show it, remove it from the registry, delete the temp folder; record the output here
  - 2026-12-02 ~17:00 MSK, `scripts/build-dev.sh` binaries, scratch `lhd --listen 127.0.0.1:38591` with `LH_HOME=/tmp/lh-live.n0Q9/home`, `LH_SECRET_STORE=memory` (the user's service and data untouched):
    `lh new --template documents "Аналитика продаж Q4" --in /tmp/lh-live.n0Q9/docs` → «Проект «Аналитика продаж Q4» создан: /private/tmp/lh-live.n0Q9/docs/Аналитика продаж Q4», files AGENTS.md, README.md, inbox/.gitkeep, out/.gitkeep, «git: первый коммит сделан» (`233a94c Little Helper: проект «Аналитика продаж Q4» по шаблону documents`);
    `lh project show` → template documents, scope `project:<id>`, the seed fact about inbox/ and out/;
    the first run showed «git: main, изменений: 1» (the seed fact was exported after the commit) → fixed: seed facts are written before the first commit; rerun shows «git: main, чисто»;
    `lh project rm` → «убран из списка проектов. Папка и файлы остались», `lh project list` → «Проектов нет»; `lh project show` after rm → exit 1 `not_found`; daemon stopped, temp folder deleted.

## 7. Desktop

- [x] 7.1 Tauri commands (`workspaces_*`, `templates_list`, `set_thread_workspace`, `workspace_open` via `lh_platform::open`) and permissions
- [x] 7.2 «Проекты» in the sidebar, list page, project page, «Новый проект» and «Добавить папку» dialogs
- [x] 7.3 Vitest `projects list`, `project page overview`, `create from the dialog`, `add folder shows the plan first`; Playwright + axe both themes (`projects screens are accessible in both themes`)
- [x] 7.4 App built from main and copied to `~/Applications/LittleHelperPreview/lh-desktop`
