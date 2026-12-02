## Why

Phase 4 (concept §5.9.2, scenarios 1 and 8: «Где мы обсуждали тариф для Альфы?» → `Тарифы.xlsx › Лист2 › C14`, `Встреча.pptx › слайд 7`): the user's documents live in project folders and a few chosen folders; the assistant and the user need to find *where* something is written, in Russian and English, without opening files one by one, and the index has to follow the files as they change.

## What Changes

- **New crate `lh-index`**: a tantivy index (BM25, the memory search's RU/EN stemming tokenizer) of chunks built from `lh-office` blocks — at most ~1500 characters, never across a sheet, slide, page or section, starting with the block context (header row, slide title, heading) — with per-block locators stored next to the text; a SQLite manifest (`files.db`: path, root, size, mtime, BLAKE3 hash, projects, chunks, status, error). Sync reads only files whose size/mtime changed *and* whose hash differs (or whose project set changed), drops vanished files and files of removed roots. Ignore rules: `.gitignore`/`.ignore`/`.lhignore` (also outside git repositories), hidden files and folders, files above the size limit, Office lock files (`~$…`), unsupported types, Little Helper's own and secret folders. A `notify` watcher (FSEvents/inotify) with debounce (1.5 s quiet, 10 s max) re-checks changed paths. Search: query stems against text and (boosted ×2) file names, filters by project, kind and folder; each hit names the best line's locator (a cell for spreadsheet rows), a snippet and UTF-16 highlight ranges.
- **Daemon service** (`lhd::files`): index in `<cache>/files-index` (rebuildable), roots = setting `index.roots` + every registered workspace project folder; sync at start, on `index.*` settings changes, on project changes and on request; progress over SSE; watcher restarted after each sync.
- **Settings** `index: {enabled: true, roots: [], max_file_mb: 50, include_hidden: false, watch: true}`.
- **API**: `GET /v1/index`, `POST|DELETE /v1/index/roots`, `POST /v1/index/rebuild`, `GET /v1/index/file?path=`, `GET /v1/index/events` (SSE `index`), `GET /v1/search?q=&project=&kind=&path=&limit=` (hits grouped by file). `/v1/health` feature `files`.
- **Tool** `files_search {query, project?, kind?, limit?}` (risk `read`, untrusted output, no approval; `project: "current"` = the thread's project).
- **CLI** `lh index status|add|rm|rebuild`, `lh search <query> [--project] [--kind] [--json]`.

Out of scope (noted in design): vector embeddings and hybrid ranking (later, needs a local embedding model), OCR, battery-aware pausing, Numbers/Keynote/Pages, indexing code files.

## Capabilities

### New Capabilities
- `file-index`: what is indexed, incremental sync, watcher, search with locators, settings, API, `files_search`.
- `cli-index`: `lh index …` and `lh search`.

### Modified Capabilities
None (`daemon-health` lists features from the merged routers; the new feature name is data).

## Impact

- New crate `crates/lh-index` (deps: lh-office, lh-memory tokenizer, tantivy, rusqlite, ignore, notify, blake3).
- `crates/lhd/src/files.rs`, `files_api.rs`, `files/tools.rs`; `settings.rs` (`index:`); `lib.rs` (service, router, tools); `lh-proto::files`, `lh-proto::compat::FILES`.
- `crates/lh-cli/src/index.rs`; `lh-cli` main.
