## Context

add-daemon-secret-writes design.md §3: login-keychain items carry a partition list; code without a Team ID is identified by its cdhash, which changes with every build, so each new `lhd` build that reads an item costs one dialog per item. The service pointed at `target/debug/lhd`, which every agent's build overwrites.

## Decisions

1. **Pinned path in the data directory**: `paths::service_binary(&Paths) = <data>/bin/lhd`. It follows `LH_HOME` (`$LH_HOME/data/bin/lhd`), so tests never touch real paths. The backup repository is `<data>/backup/` and exports only memory, so the binary is never committed.
2. **Copy, then rename**: the build is copied to `<data>/bin/.lhd.new`, made `0755`, and renamed over `lhd`. A running daemon keeps its open (old) file; on APFS `fs::copy` clones, so the copy costs no space. The embedded code signature travels with the Mach-O, so the copy has the same cdhash as the build.
3. **Refusal on macOS only**: a source whose signature changes on every build (`Signature::changes_on_rebuild`: ad-hoc or unsigned) or whose signature cannot be read is refused without `--allow-unsigned`, before anything is written. Linux has no binding of secrets to binaries; it is not checked.
4. **Code hash**: macOS shows `cdhash:<hex>` from `codesign -d -vvv` (`CDHash=`), the value a partition list holds; elsewhere (or when codesign fails) `content:<hex>`, a SipHash of the bytes — it identifies a build, it is not a security measure. Version is the first line of `<lhd> --version` (clap answers before the daemon starts anything, so no Keychain access).
5. **Update only on request**: `lh service update` compares bytes; same bytes → nothing replaced, no restart. Otherwise it replaces the copy and restarts (or loads) the service. A definition that runs another path (installs from before this change) is rewritten to the pinned copy.
6. **Newer build**: status and doctor compare the `lhd` next to the running `lh` (the build `update` would take) with the running program: newer = modified later and a different code hash. A newer build is a note (doctor `ok`), an unpinned service a `warn`.
7. **Testability**: `lh_client::service::Ctx` gets `probe: fn(Os, &Path) -> BinaryInfo` (`signing::describe` for real use), so refusal and output are tested with fake scripts on any OS.

## Risks

- Disk: one extra `lhd` (~250 MB debug on Linux, where copies are not clones). Acceptable; `lh service uninstall` keeps it (data dir), deleting `<data>/bin` is safe.
- The user's current service keeps running `target/debug/lhd` until they run `lh service update` once; `lh service status`/`lh doctor` warn about it.
