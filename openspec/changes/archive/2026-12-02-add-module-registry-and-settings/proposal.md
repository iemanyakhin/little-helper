## Why

Phase 3 (docs/plans/phase-3.md, item B2) adds the opt-in module "Productivity and goals" (concept §5.13). It must turn on and off at run time without a restart: its screens, tools and scheduler jobs appear only when it is on, and a disabled module costs no tokens. Today `settings.yaml` is read by many parts of the daemon, but clients can change only `default_model`, there is no validation, no change notification and no notion of a module. Settings must also be changeable by a phrase in chat, with confirmation (concept §5.13, §5.15).

## What Changes

- Typed settings document over the API: `GET /v1/settings` returns the effective settings (defaults filled in); `PATCH /v1/settings` takes a JSON merge patch, validates keys, types and ranges, writes only the affected keys of `settings.yaml` (comments kept) and applies them on the fly.
- `settings_changed` events on `GET /v1/settings/events` (SSE) for API changes and for edits of the file; keys read only at daemon start are reported as `restart_required`.
- Module registry in the daemon: modules declare parts, screens, tools and scheduler jobs; `GET /v1/modules` lists them with their state. The module `productivity` (parts `goals`, `weekly_review`) is declared and off by default.
- Tools can belong to a module (and part): they are offered to the model only while it is enabled, checked at every model call; calls to them while it is off fail without running.
- Settings schema for goal nudges (`nudges:`, concept §5.15): tone, stall rule, frequency, channels, quiet hours, daily limit, reflection. Schema and validation only.
- Agent tools `settings_get` and `settings_change`; the latter always asks for approval, shows old → new values and what a module toggle changes, and refuses keys that widen the agent's permissions.
- CLI: `lh settings get|set|reset`, `lh module list|enable|disable`.
- Desktop: no UI change; `GET`/`PATCH /v1/settings` stay compatible (`default_model` keeps its place, new fields are additive).

Out of scope: the `lh-tasks` crate and any module tools, screens or job implementations (B3–B7); a scheduler (jobs are declared, nothing runs them yet); nudge behavior and per-goal overrides; the settings UI (comes with the redesign, track A); onboarding question; "delete all module data" button; multi-device settings merge beyond the existing git backup copy.

## Capabilities

### New Capabilities
- `settings`: typed settings document, merge-patch API with validation, change events, nudge settings schema, settings tools for the agent.
- `module-registry`: modules with parts, screens, tools and jobs; module state from settings; tool gating at every model call; data kept when off.
- `cli-settings`: `lh settings` and `lh module` commands.

### Modified Capabilities
None (`daemon-models` "Default model setting over the API" stays true as written).

## Impact

`lhd`: `settings.rs` (shared handle, schema, patch, line-preserving YAML edits, events), new `modules.rs`, `settings_api.rs`, `tools/settings.rs`; tool registry entries get an optional module scope and an "always ask" flag; the runner filters tools per model call. `lh-proto`: `SettingsView` gains `values` and `restart_required`, new `SettingsChanged`, `ModuleInfo`. `lh-client`: `patch_settings`, `modules`. `lh-cli`: two command groups. No new dependencies.
