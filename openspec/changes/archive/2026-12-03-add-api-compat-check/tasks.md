## 1. Protocol and daemon

- [x] 1.1 `lh_proto::compat`: catalog, `Compat::check`, `is_unknown_route`; `Health.features` (serde default), API level 2
- [x] 1.2 lhd router: `Features::add` registry, composer routes split out, health lists features; test `health_lists_features` (catalog equality, route probes)

## 2. Clients

- [x] 2.1 `lh_client`: unknown-route errors suggest `lh service update`
- [x] 2.2 `lh doctor`: daemon check warns with missing features (`doctor_warns_about_an_outdated_service`)
- [x] 2.3 Desktop core: `DaemonStatus.api/missing/outdated`, unknown route → `service_outdated` (test `outdated_service` against a fake api-1 daemon)

## 3. Desktop UI

- [x] 3.1 Window banner with copy button, screen hint (`OutdatedNotice`), `commandError` mapping, health re-check
- [x] 3.2 Fake bridge `missing` option; Vitest `compat.test.tsx`; Playwright `compat.spec.ts` both themes + axe
- [x] 3.3 Preview app rebuilt (`~/Applications/LittleHelperPreview/lh-desktop`)
