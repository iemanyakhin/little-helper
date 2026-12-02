## 1. Format and rendering

- [x] 1.1 `template.rs`: `template.yaml`, variables (built-ins, defaults, unknown/missing refused), minijinja strict + fuel, render globs, path checks, allowlisted post-create parser; tests `variables_rendering`, `strict_undefined_fails_rendering`, `template_paths_stay_inside`, `post_create_commands_are_allowlisted`, `template_names_and_variables_checked`
- [x] 1.2 `build.rs` embeds `templates/`; built-ins `general`, `code` (+ OpenSpec skeleton, CLAUDE.md, post-create `openspec init`), `documents` (`inbox/`, `out/`), `research` (`sources/`, `notes/`, `report.md`); test `builtins_load_and_declare_their_parts`

## 2. Sources and save

- [x] 2.1 `sources.rs`: resolve (git URL → path → built-in → saved), list, git clone into the cache; tests `resolve_builtin_local_path_and_unknown`, `git_template_is_cloned_and_loaded`
- [x] 2.2 Save a project as a template; test `save_a_project_as_a_template`

## 3. API and CLI

- [x] 3.1 `GET /v1/templates`, `GET /v1/templates/{name}`, `POST /v1/templates`; test `templates_api_lists_builtins`
- [x] 3.2 `lh template list|show|save`; test `template_cli`
