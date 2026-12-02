## Decisions

- **Optional and never blocking an edit.** No `soffice` → no preview lines. A conversion error or timeout → `preview: unavailable (<reason>)` in the details; the user still sees the diff and can approve.
- **Profile.** `-env:UserInstallation=file://<cache>/office/lo-profile`, created once with `registrymodifications.xcu` setting `OOXMLRecalcMode`/`ODFRecalcMode` to 0 (always recalculate) and `FirstRun=false`. The user's own LibreOffice profile is never used (ADR 0004: shared profiles lose files silently).
- **Queue.** A process-wide mutex: one conversion at a time (memory on small Macs; one profile). Before and after are two sequential jobs in separate folders (same file names would otherwise overwrite each other).
- **Checks.** Exit code is ignored; the PDF must exist. The process is polled and killed after 60 s.
- **Where it runs.** In `office_edit`'s `prepare_in`, which is synchronous on a runtime worker: wrapped in `tokio::task::block_in_place` on the multi-thread runtime (the daemon), direct call otherwise (tests).
- **Tests without LibreOffice.** Shell scripts stand in for `soffice`/`pdftoppm` (they write the files the real tools would), which tests the pipeline, the profile, folder separation, the missing-PDF check and the timeout. A live render is not part of CI.
