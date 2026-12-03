## 1. Daemon

- [x] 1.1 `lh_proto::auth` (`ChatgptAuthStatus`, `LoginState`), feature `chatgpt_login` in `compat::FEATURES`; `lhd::auth_api` routes, `Options::with_chatgpt`, `main` opens the browser; lhd tests `sign_in_started_by_the_app` («Sign-in started by the app»), `sign_in_unavailable_without_source` («No sign-in source»), `health_lists_features` probe

## 2. App (Rust)

- [x] 2.1 `lh_client::service::{sign_fn, system_signer, LHD_IDENTIFIER}` shared with `lh`; `install_service` signs; desktop test `daemon_down_then_installed` («Daemon down then installed from the app»)
- [x] 2.2 Commands `chatgpt_status`, `chatgpt_login`, `calendar_connect_eventkit` (+ capabilities); error texts `not_installed`, `update_failed`, aliases `start_timeout`, `invalid_account`, `chatgpt_unavailable`; `catalog.gen.json` regenerated

## 3. Wizard (UI)

- [x] 3.1 `pages/wizard.tsx`, `lib/onboarding.ts`, `strings-onboarding.ts`, `styles/onboarding.css` (from prototypes v2), route `#/welcome`, first-run decision in `App`, Settings row and ⌘K «Настроить заново»
- [x] 3.2 Vitest `wizard.test.tsx`: «First run without the service…», «API key instead of ChatGPT…», «not on later starts; re-run from Settings…» (scenarios of `onboarding-wizard`)
- [x] 3.3 Playwright `e2e/wizard.spec.ts` (both themes, axe on every step)

## 4. Live check (user)

- [ ] 4.1 On the Mac after `lh service update` from the app: open ⌘K «Настроить заново», sign in with ChatGPT from the wizard (browser opens from the service), connect the calendar
