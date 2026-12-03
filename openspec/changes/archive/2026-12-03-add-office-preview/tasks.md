## 1. Preview

- [x] 1.1 `preview.rs`: tool lookup, profile with recalculation, queue, per-job folders, timeout, PDF check, `pdftoppm` page; tests `preview_renders_before_and_after_with_own_profile`, `preview_without_pdf_is_an_error`, `preview_times_out`, `preview_without_pdftoppm_gives_the_pdf`
- [x] 1.2 `office_edit`: preview lines in the approval details (block_in_place), failure as a note
- [x] 1.3 Desktop: preview files listed in Extended mode (`parseOfficeDiff` previews; office-diff.test.tsx)

## 2. Checks

- [x] 2.1 fmt, clippy -D warnings, `cargo test --workspace`, `openspec validate --all --strict`
- [ ] 2.2 Live render with LibreOffice (not installed on this Mac; Homebrew unavailable) — to do when `soffice` is installed

Open after archive (2026-12-03, see docs/acceptance/checklist-2026-12-03.md «Открыто после архивации»): 2.2 live render with LibreOffice — the user decided LibreOffice is not needed (checklist §9); stays unverified until `soffice` is installed.
