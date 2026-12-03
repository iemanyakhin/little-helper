## Context

The app already had a «Запустить службу» screen (`install_service`) and a first-run default model dialog. Sign-in with ChatGPT existed only in `lh` (`lh login chatgpt`), writing tokens with the CLI's own secret store. Since `keychain-single-item-vault` the daemon is the sole Keychain user: anything else reading or writing the vault item triggers another macOS dialog.

## Decisions

1. **Sign-in runs in the daemon.** `POST /v1/auth/chatgpt/login` spawns `ChatgptAuth::login` (the daemon's instance, its store) and answers as soon as the authorization URL exists (≤ 15 s). The daemon opens the browser (`lh_platform::browser::open`) with the full URL; responses only carry `AuthUrl::display` (no `id_token_hint`). A second start while waiting joins the attempt. The app polls `GET /v1/auth/chatgpt` every 1.5 s. Why not the app: the app binary is a different code signature, so it would cost its own Keychain approval.
2. **Wizard is outside the shell.** It needs to work before the service runs (no data context), so `Main` renders it instead of the service screen/shell when it is the first run or the route is `#/welcome`.
3. **«First run»** = no «done» flag on this Mac (`localStorage lh.onboarding.done`) and (service not running or no default model). Finishing or skipping sets the flag; re-running clears nothing.
4. **Install progress.** `install_service` is one call (pin, define, start, health); the wizard advances the three step labels on a timer and marks all done on success — honest enough for a < 2 s operation, without a channel.
5. **Calendar**: «Подключить» first shows our explanation, then `calendar_connect_eventkit` → `POST /v1/calendar/accounts {kind: eventkit}`; the macOS prompt is attributed to `lhd` (ADR 0008).

## Risks

- Live sign-in through the daemon under launchd is unverified (browser opening from a LaunchAgent works for `open`, not tested on the user's Mac). Fallback: the URL is shown in the wizard to open by hand.
