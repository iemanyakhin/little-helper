## ADDED Requirements

### Requirement: Error catalog
Every error code the daemon, the model client and the app produce SHALL map to a title (what happened), an app hint (what to do, without commands, file paths or codes) and a CLI hint, in Russian and English. Other spellings of a code (`rate_limited`, `keychain_timeout`, `budget`, `timeout`, …) SHALL map to the same entry; an unknown code SHALL get the generic `internal` entry. The desktop copy of the catalog SHALL be generated from the Rust catalog and checked by a test.

#### Scenario: Known, aliased and unknown codes
- **WHEN** the texts of `rate_limited`, `keychain_timeout`, `no_model` and `something_new` are asked for
- **THEN** they are the entries `rate_limit`, `secret_store_timeout`, `no_model` and `internal`; no title or app hint contains `[`, `lh ` or `.yaml`

#### Scenario: Desktop copy in sync
- **WHEN** the Rust catalog changes and `catalog.gen.json` is not regenerated
- **THEN** the lh-core test `ui_catalog_is_up_to_date` fails

### Requirement: Human errors in the app
The desktop app SHALL show an error as its title and hint, with one action button when the error has one (settings for `no_model`, `auth`, `module_disabled`; Extensions for `mcp_unavailable`). The raw `[code] message` SHALL be shown only in Extended mode, under «Подробности для разработчика». For `invalid_request`, `conflict` and `ambiguous` the daemon's message SHALL follow the hint.

#### Scenario: A failed answer in Simple and Extended mode
- **WHEN** a turn fails with class `auth` and message `no key for fake`
- **THEN** the chat says «Модель не пустила: ключ не подошёл или вход устарел. Войдите заново или замените ключ в Настройках.» with the button «Открыть настройки» and without `[auth]`; in Extended mode the details hold `[auth] no key for fake`

#### Scenario: Command errors
- **WHEN** a command fails with `not_found`, with `invalid_request` «invalid email», or the service lacks the route
- **THEN** the texts are the `not_found` title and hint, the `invalid_request` title and hint followed by «(invalid email)», and the `service_outdated` texts

### Requirement: Human errors in the CLI
Human output of a failed `lh` command or turn SHALL print the title, then «Что сделать: <CLI hint>», then «Подробности: [code] message» (English with `LH_LANG=en`); `--json` output SHALL NOT change.

#### Scenario: Failed turn in the terminal
- **WHEN** `lh chat` gets a turn failure `auth` «bad key»
- **THEN** stderr has «Модель не пустила…», a «Что сделать:» line naming `lh login chatgpt`, and «Подробности: [auth] bad key», and the exit code is 1

### Requirement: Human errors in Telegram
A failed Telegram answer SHALL say what happened and what to do in `ui.language`, without the error class, file paths or `lh` commands; bot texts about a module that is off or an internal error SHALL point to the app instead of commands and logs.

#### Scenario: Network failure in Telegram
- **WHEN** the model call fails with class `network`, then `auth` with `ui.language: en`
- **THEN** the bot answers «Нет связи с сервисом модели. Проверьте интернет и повторите через минуту.», then «The model refused access: the key is wrong or the sign-in expired. Sign in again or replace the key in Settings.»
