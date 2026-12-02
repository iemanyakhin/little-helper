## Context

`add-projects` creates projects from a `Template` value; this change defines what a template is and where it comes from. Constraints: templates may come from strangers' git repositories (concept: «Обмен шаблонами через git-репозитории»), so loading one must be inert; templates must work offline (built-ins embedded); the daemon runs unattended at night, so nothing may prompt.

## Decisions

1. **minijinja, strict, with fuel.** The concept names minijinja. Strict undefined turns a typo into an error at create time (before any file is written — rendering happens in memory first). Fuel (200 000 per file) bounds loops in hostile templates. Only text files matching `render` are rendered; binary files are copied. Rendered paths are re-checked (no `..`, absolute paths, `.lh/`, `.git/`) — a variable value like `../x` cannot escape.
2. **No shell in post-create.** Commands are split into argv by a tiny quote-aware splitter; `; | & > < $ \`` and newlines are refused; the program must be in the allowlist. The concept's example `git init && git add -A && git commit` is not needed: create already makes the repository and the first commit. Commands run in the project folder with stdin closed, a 5-minute timeout each, output tail kept (4 KiB), stopping at the first failure. They run only after approval (API flag, CLI prompt, tool approval card, app checkbox or «Выполнить» on the project page).
3. **Built-ins embedded by `build.rs`.** `templates/<name>/…` is walked at build time into `(path, bytes)` pairs; no runtime lookup of the repo, no `include_dir` dependency. `templates/README.md` documents the format for humans.
4. **Git URLs are cloned, never executed.** `git clone --depth 1 --no-recurse-submodules` with `core.hooksPath=/dev/null`, no prompts (`GIT_TERMINAL_PROMPT=0`, ssh BatchMode) into `<cache>/templates/<fnv(url)>`; re-resolving replaces the clone. The template's origin (the URL) is recorded in `project.yaml`.
5. **Name resolution order**: git URL → path → built-in → saved. Saving under a built-in name is `conflict`, so a saved template can never shadow a built-in.
6. **Save** copies the project's tracked files (`git ls-files --cached --others --exclude-standard`, or every file outside `.git/` and `.lh/` without a repository), replaces the project's name and id by `{{ project_name }}` / `{{ project_id }}` in `AGENTS.md` and `README.md` only when they have no template syntax of their own, renders only those two, keeps skills and policy, writes atomically (temp folder + rename) into `<data>/templates/<name>/`.
7. **`code` + OpenSpec without requiring the CLI.** The skeleton (`openspec/config.yaml` with `schema: spec-driven` and a context block, `specs/.gitkeep`, `changes/archive/.gitkeep`) is what `openspec init --tools none` 1.16 creates, so `openspec validate` works in a fresh project even if the CLI is installed later; the pending post-create `openspec init --tools codex,claude` adds the tools' skills and commands when the user approves it.

## Risks / Trade-offs

- A template may legitimately want a shell pipeline; it has to ship a script and call it through an allowlisted program (`make`, `npm run …`) — deliberate.
- Office skills (docx/xlsx/pdf) are referenced in `documents` but reading office files is wave 2 (`add-office-read`); the README says so.
