## 1. Where search lives

A screen of its own (`#/search/<query>`), not a palette panel: results with snippets need width, filters and actions; the query in the route lets ⌘K, links and the back button land on the same result. The sidebar entry comes after «Память» (the Simple-mode order of chat, projects and memory stays). ⌘K stays the command palette; typing ≥ 2 characters adds one forced item «Искать «…» в документах» after the command groups, so commands keep the first place and Enter on a query that matches no command searches documents.

## 2. Results

Groups come from the daemon already ordered by each file's best hit; each group shows at most three hits (more behind «ещё N»). The locator label is the citation's place (`Лист1!A4`); the snippet's matched words are marked from the daemon's UTF-16 ranges (the JavaScript string index), so highlighting does not re-implement stemming in the app. The folder is shown with `~` for the home folder. Typing searches after 300 ms; filters search at once.

## 3. Opening files safely

The page never names a program: `search_open {path, reveal}` asks the daemon `GET /v1/index/file?path=` and opens only when the exact path is an indexed file, with `open` / `open -R` (Linux: `xdg-open` of the file or its folder) through `lh_platform::open::open_file` — a fixed program, the path as one argument, no shell. Relative paths and `..` segments are refused before the daemon is asked. A file that disappeared since indexing is reported as `missing`.

## 4. Extended mode

Simple mode shows only the search and a one-line index summary («В индексе N файлов из M папок»). Extended mode adds the index panel (state with progress while indexing — the screen re-reads the status every second then — counts, size, watcher, folders with source, add/remove, rebuild, read errors). Project folders cannot be removed there: they follow the project list.
