## ADDED Requirements

### Requirement: First-run wizard
The desktop app SHALL open a wizard on its first start (no «done» flag and either no running service or no default model) with the steps service, who answers, model, modules and calendar, first requests. Before installing the service the wizard SHALL explain the macOS Keychain dialog («Разрешать всегда»); before connecting the calendar it SHALL explain the macOS calendar prompt. Installing SHALL run the same logic as `lh service install`. The happy path SHALL need no Terminal.

#### Scenario: First run without the service
- **WHEN** the app starts for the first time, the service is not running and no model is set
- **THEN** the wizard shows the Keychain explanation before anything is installed; «Установить службу» installs and starts it; signing in with ChatGPT, choosing the model, turning on «Дела и входящие» and connecting the calendar (after its explanation) lead to «Попробуйте», and a first request opens the chat with it

#### Scenario: API key instead of ChatGPT
- **WHEN** the person chooses «У меня есть ключ API», picks OpenRouter and saves a key
- **THEN** the key goes to the daemon (`secret_set`), the wizard says it is stored and never shows the value

### Requirement: Re-runnable wizard
After it is finished or skipped the wizard SHALL NOT open by itself; Settings → «Настроить заново» and ⌘K «Настроить заново» SHALL open it again, and each step SHALL show what is already set up instead of redoing it.

#### Scenario: Re-run from Settings
- **WHEN** the app was set up and the person opens «Открыть мастер» in Settings
- **THEN** the wizard opens on the service step saying the service is installed and running, and «Пропустить настройку» returns to the app

### Requirement: Install signs like the CLI
The app's service install SHALL pin `lhd` and, on macOS, sign an ad-hoc build with the dev identity exactly as `lh service install` does.

#### Scenario: Daemon down then installed from the app
- **WHEN** the app installs the service with the `lhd` next to it
- **THEN** the service definition runs the pinned copy and the daemon answers
