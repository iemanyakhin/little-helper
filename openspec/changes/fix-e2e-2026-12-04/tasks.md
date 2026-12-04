## 1. Codex streamed text (#25)

- [x] 1.1 `Job::event` moves a grown `message` event to a new `seq`; lhd test `streamed_text_reaches_pollers_that_follow_with_after` («Streamed text reaches pollers that follow with after»)
- [x] 1.2 `lh code` prints only the unprinted tail; CLI test `code_task_from_the_command_line` («Code task from the command line», message streamed over several polls)

## 2. Weekly review (#26)

- [x] 2.1 `STALE_DAYS` expiry in `current`/`get`/`list`/`start`; lhd test `stale_open_review_is_closed_automatically` («Stale open review is closed automatically»)
- [x] 2.2 `lh review` says when it continues; CLI test `continued_review_says_so` («Continued review says so»)
- [x] 2.3 Review screen asks «Продолжить» / «Начать заново»; UI tests `review_continue_or_restart` («Review from an earlier day asks to continue or start over»)
- [x] 2.4 e2e scenario 11.1 and 12.2 rewritten

## 3. Skills with links (#27)

- [x] 3.1 `find_within`/`scan_within`, git imports bounded by the clone; unit tests `links_inside_a_git_source_are_followed_once_and_links_out_are_refused`, `a_local_folder_with_links_to_the_same_skill_imports_it_once` («Links inside a source are followed once, links out are refused»)

## 4. `/project` (#28)

- [x] 4.1 CLI `find_project` workspace first, outcomes after, names listed; `lh threads --project` accepts an outcome; CLI test `cli_project_prefers_the_workspace_project` («CLI project prefers the workspace project»)
- [x] 4.2 App `/project` uses `findProjectTarget`; UI unit test («/project prefers workspace projects»)
