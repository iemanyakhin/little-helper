## 1. Daemon

- [x] 1.1 `Workspaces::remove(key, forget_memory)`; `?forget_memory=`; `WorkspaceRemoved`; tests `workspace_rm_memory::remove_keeps_the_memory_by_default`, `remove_with_forget_memory_erases_the_projects_facts`

## 2. CLI

- [x] 2.1 `lh project rm --forget-memory|--keep-memory`, the question in a terminal; test `projects::project_rm_offers_to_forget_memory` («Remove a project with its memory»)

## 3. App

- [x] 3.1 `workspace_remove { forgetMemory }`; the switch in the remove dialog; vitest `projects-page.test.tsx` «remove asks whether to erase the project memory»
