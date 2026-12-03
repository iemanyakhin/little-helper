## 1. What is indexed

Roots = `index.roots` (user's choice, `~` expanded) ∪ folders of registered workspace projects with status `ok`. A file belongs to every project whose folder contains it (project filter); its manifest `root` is the deepest root containing it. Never indexed, even inside a root: the Little Helper data/config/cache folders and `lh_platform::paths::secret_dirs` (`~/.ssh`, keychains, …); adding such a folder as a root is refused.

Ignore rules come from the ripgrep `ignore` walker: `.gitignore`, `.ignore`, `.git/info/exclude`, plus `.lhignore`, honored outside git repositories too (`require_git(false)`), parents' ignore files included. Hidden entries are skipped unless `index.include_hidden`. Files above `index.max_file_mb` (default 50) are skipped by the walker. Office lock files (`~$x.xlsx`, `.~lock.x#`) and unsupported extensions are skipped. A single changed path from the watcher is checked the same way: every folder between it and its root must pass the walker (a file inside an ignored folder is ignored although no rule names the file).

## 2. Chunks and locators

`lh-office` blocks are grouped into chunks of about 1500 characters, never across a unit (sheet, slide, page, section). A chunk starts with the context of its first block (header row, slide title, heading), so a chunk of rows 200–240 still carries the column names. Next to the text the chunk stores `locs`: for every block, the line where it starts, its kind and its locator. A hit's locator is the block of the best line (most query stems), refined to the cell for spreadsheet rows (`lh_office::refine`). Snippets are cut around the first match (240 characters); highlight ranges are UTF-16 offsets because the desktop app is JavaScript.

## 3. Incremental sync

The manifest (`files.db`, SQLite) holds path, root, size, mtime (ns), BLAKE3 hash, projects, chunks, status (`ok`/`error`), error, indexed_at. Sync: walk → for each file, same size+mtime+projects → skip; otherwise hash: same hash and projects → only the manifest's size/mtime change (`unchanged`); else read and replace its chunks. Manifest rows not found by the walk (deleted, now ignored, root removed) are deleted with their chunks. Files are read in parallel (half the cores, at most 4) in batches of 64, committed per batch, so progress is visible and a cancel loses at most one batch. A file that cannot be read is recorded with `status = error` (listed in the status view) and not retried until it changes.

Rebuild = clear everything, then sync. The index directory carries a schema version file; another version or an unreadable index is wiped and rebuilt — it is a cache.

## 4. Watcher

`notify::recommended_watcher` (FSEvents on macOS, inotify on Linux) on every root, recursive. Paths are collected until 1.5 s pass without an event (at most 10 s after the first), then `FileIndex::update(paths)`: existing files re-checked (ignore rules, hash), new folders walked, missing paths dropped with everything below them. The watcher is restarted after each full sync with the current roots; a root that cannot be watched is logged and still synced at start and on changes of settings or projects. `index.watch: false` turns it off.

Priority: indexing runs on blocking threads with at most 4 readers; there is no battery pause yet (concept §5.9 mentions it; later change with `lh-platform` power state).

## 5. Search

Query stems (`lh_memory::similarity::stems`: lowercase, ё→е, stop words, Snowball RU/EN by script) become `Should` term queries on `text` and on `name` (boost 2); filters are `Must` terms on `project` and `kind`; a folder filter is applied after ranking (fetching 5× more). BM25 ranks chunks with more distinct query words and rarer words higher. The API groups hits by file in rank order of each file's best hit.

Vector embeddings (concept: hybrid index with a multilingual local model) are **out of scope** here: they need a local embedding model download and a vector store decision; BM25 with stems covers RU/EN word forms. A later change adds them and fuses with RRF like memory search.

## 6. Daemon service and API

`Files` owns the index (`<cache>/files-index`), a background loop (sync 2 s after start, then on every kick: `index.*` settings change, workspace event, API add/remove root, rebuild), the watcher and a broadcast channel for SSE `index` events (`progress`, `done`, `updated`). Status combines settings, roots (with source `settings`/`project`, existence, per-root file and error counts), the running progress, the last report and the 20 newest read errors. `GET /v1/index/file?path=` answers 200 only for indexed files: the desktop app opens or reveals a file only after this check (allowlisted opener, `add-search-ui`).

`files_search` and `office_*` are `read` tools with untrusted output: no approval, and they stay approval-free after untrusted content (agent-loop asks again only for `external` calls).

## 7. Performance (measured 2026-12-02, MacBook Pro M4, release build)

`cargo test -p lh-index --release -- --ignored performance_1000_files`: 1,000 generated files (XLSX, DOCX, PPTX, PDF, Markdown in equal parts) indexed in **1.33 s**; a re-sync without changes 0.01 s; 1,000 chunks, 4.4 MiB on disk; 200 two-word queries: p50 **2.3 ms**, p95 **3.0 ms**. Targets: < 60 s and p95 < 100 ms.
