## Context

Clients and the daemon ship together but run separately: the service runs a pinned `lhd` copy that only `lh service update` replaces (pin-service-binary), so a newer app regularly meets an older daemon.

## Decisions

1. **Feature groups, not a version comparison.** Semantic versions do not change between dev builds; a feature list says exactly which screens can work. The API level is bumped to 2 to mark "health lists features"; a daemon without the field is API 1 with no features.
2. **Derived from the routers.** `lhd::Daemon::router` merges each feature router through a small `Features::add(names, router)` helper, so a group is listed only if its routes are compiled in. The catalog `lh_proto::compat::FEATURES` (needed by clients without depending on lhd) is checked against the daemon's list by `health_lists_features`, which also probes one route per group. `telegram_chat` has no route of its own and is declared with the Telegram router it runs behind. Core routes (threads, models, settings, memory, insights) are API level 1 and not listed.
3. **Client side compares with its own build.** The app and `lh doctor` treat every catalog entry the daemon lacks as "service older than the client". A newer daemon (superset) is fine.
4. **Unknown route ⇒ outdated.** The daemon's fallback 404 (`not_found`, `unknown route`) can only mean the running daemon lacks the route the client of this build calls, so the app maps it to `service_outdated` regardless of the feature list (covers routes added inside an existing group).
5. **UI.** One banner in the window (not per screen), a hint card in place of screens whose feature is missing (map page → feature in `lib/compat.ts`), chat banner shows the hint only when health did not already know. Health is re-checked on reconnect, every 30 s and after a `service_outdated` error, so updating the service clears the banner without a restart.

## Risks

- A route added to an existing group is not visible in `features`; decision 4 still turns it into the hint on first use.
