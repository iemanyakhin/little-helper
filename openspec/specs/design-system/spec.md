# design-system Specification

## Purpose
The desktop app's design system: tokens as the source of truth, contrast and accessibility baseline, themes, Simple and Extended modes, the shared component set, and the app serving the new UI.

## Requirements

### Requirement: Tokens as the source of truth
Design tokens SHALL be defined only in `docs/design/tokens/tokens.json` (W3C DTCG). A generator SHALL turn every non-primitive token into a CSS variable with the `--lh-` prefix in `apps/desktop/ui/src/styles/tokens.css`, theme roles once per theme (light, dark). The UI build SHALL fail when the generated file differs from what the generator produces. Components SHALL use role variables (or Tailwind utilities mapped onto them), not raw colour values.

#### Scenario: Stale tokens detected
- **WHEN** `tokens.json` changes and `tokens.css` is not regenerated
- **THEN** the token check reports the file as stale and exits with a non-zero status

#### Scenario: Every role in both themes
- **WHEN** the generator runs
- **THEN** every `theme.light.*` role has a `--lh-*` variable for the light theme and the same variable for the dark theme

### Requirement: Contrast and accessibility baseline
In both themes text roles (`text.primary`, `text.secondary`, `accent.text`, status and privacy foregrounds) SHALL have a contrast ratio of at least 4.5:1 on every background they are used on, text on the accent at least 4.5:1, and the focus ring at least 3:1 against the window background. Every interactive component SHALL be reachable with the keyboard, have an accessible name, and show a visible focus ring; animations SHALL be disabled when the OS asks for reduced motion.

#### Scenario: Contrast pairs pass
- **WHEN** the contrast of the role pairs is computed from `tokens.json`
- **THEN** every pair meets its minimum in the light and the dark theme

#### Scenario: Gallery passes an accessibility check
- **WHEN** the «Компоненты» page is opened in WebKit in the light and in the dark theme and checked with axe
- **THEN** there are no serious or critical violations, including colour contrast

### Requirement: Theming
The UI SHALL follow the OS appearance by default. The user SHALL be able to choose light, dark or system; the choice SHALL be kept on the device and applied before the first paint as `data-theme` on the root element (absent for system).

#### Scenario: Follows the OS
- **WHEN** no theme was chosen
- **THEN** the root element has no `data-theme` and the colours come from the OS appearance

#### Scenario: Manual theme kept
- **WHEN** the user chooses the dark theme and the window reloads
- **THEN** the root element has `data-theme="dark"`

### Requirement: Simple and Extended modes
The UI SHALL have one global mode switch, Simple by default. Extended mode SHALL only add elements (panels, columns, details); it SHALL NOT move or remove elements that exist in Simple mode. The switch SHALL be available as a ⌘K command «Расширенный режим» and SHALL be kept on the device. Approval cards SHALL show the same decision buttons in both modes.

#### Scenario: Simple by default
- **WHEN** the UI starts for the first time
- **THEN** the mode is Simple and Extended-only content is not rendered

#### Scenario: Switch from the palette
- **WHEN** the user opens ⌘K and runs «Расширенный режим»
- **THEN** the mode is Extended, Extended-only content appears, and the mode is still Extended after a reload

#### Scenario: Approval in both modes
- **WHEN** an approval card is shown in Simple and in Extended mode
- **THEN** both show «Разрешить», «Отклонить» and «Разрешить для этой ветки»; Extended additionally shows the raw arguments

### Requirement: Component set
The design system SHALL provide Button, Input, Textarea, Select, Switch, Dialog, Popover, Tooltip, Command palette, Tabs, Badge, Card, Toast, Skeleton, ScrollArea, Sidebar layout, Approval card, Tool-call line and Message bubble. A dev page «Компоненты» SHALL show each of them with its variants and SHALL switch theme and mode in place.

#### Scenario: Gallery lists every component
- **WHEN** the «Компоненты» page is rendered
- **THEN** it has one section per component of the list

#### Scenario: Approval from the keyboard
- **WHEN** an approval card is pending and the user presses ⌘Enter, or Esc on another pending card
- **THEN** the first is allowed and the second denied

#### Scenario: Tool-call line expands
- **WHEN** the user activates a collapsed tool-call line
- **THEN** its details are shown and the line reports `aria-expanded="true"`

#### Scenario: Palette finds a command typed in the wrong layout
- **WHEN** the user types «ctujlyz» in ⌘K
- **THEN** the command «Сегодня» is listed

### Requirement: Desktop app serves the new UI
The Tauri app SHALL embed the built UI (`apps/desktop/ui/dist`): the main window loads `index.html` and the quick ask window loads `quick.html`, both built on the design system. The legacy pages SHALL stay in the build unchanged and reachable through «Старый интерфейс» until the user approves the new screens; `open-thread` and `choose-model` events from the quick ask window SHALL open the thread or the model choice in the new main window.

#### Scenario: Legacy chat reachable
- **WHEN** the user runs «Старый интерфейс» from ⌘K in the new shell
- **THEN** the legacy chat page `legacy/index.html` opens

#### Scenario: Open a thread from quick ask
- **WHEN** the shell receives `open-thread` with a thread id
- **THEN** the new chat opens that thread (`#/chat/<id>`)

### Requirement: UI under the app CSP
The built UI SHALL run under the app's Content Security Policy without violations.

#### Scenario: UI under the app CSP
- **WHEN** the built UI is served with the CSP from `tauri.conf.json` and the gallery and the migrated screens are opened in WebKit
- **THEN** the pages log no CSP violations or errors
