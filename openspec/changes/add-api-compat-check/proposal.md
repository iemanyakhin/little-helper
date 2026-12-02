## Why

The service runs a pinned copy of `lhd` that changes only with `lh service update`, so the desktop app (and `lh`) are often newer than the running daemon. On 2026-12-02 the app showed a raw «[not_found] unknown route» on «Проекты» because the service predated `/v1/workspaces`. Clients need to know what the running daemon serves and say plainly what to do.

## What Changes

- `GET /v1/health` gains `features`: the feature groups the daemon serves (`backup`, `calendar`, `inbox`, `clarify`, `tasks`, `goals`, `briefs`, `telegram`, `telegram_chat`, `reviews`, `reminders`, `workspaces`, `composer`, `secrets`). The list is derived from the routers lhd merges, and a test checks it equals the catalog `lh_proto::compat::FEATURES` and that every listed group answers its routes. API level becomes 2.
- `lh_proto::compat`: the catalog, `Compat::check(&Health)` (old API level, missing features), `is_unknown_route`.
- Desktop app: health (startup, reconnect, every 30 s and after an unknown call) reports `api`, `missing`, `outdated`; an outdated service gets one window banner «Служба устарела: обновите её — lh service update» with a copy button; screens whose feature is missing show the same hint instead of loading; the daemon's unknown-route 404 becomes `service_outdated` with that hint.
- `lh doctor`: the `daemon` check warns with the missing features and `lh service update`; `lh_client` errors for an unknown route suggest the same command.

## Capabilities

### Modified Capabilities
- `daemon-health`: the health body lists `features`; API level 2.
- `desktop-app`: outdated service banner and screen hints.
- `cli-doctor`: the daemon check compares features.

## Impact

`crates/lh-proto` (compat module, `Health.features`), `crates/lhd` (router feature registry, composer routes split out), `crates/lh-client`, `crates/lh-cli` (doctor), `apps/desktop` (core health, error mapping, banner, screen gate, fake bridge). Older clients ignore the new field; older daemons simply lack it (treated as API 1 with no features).
