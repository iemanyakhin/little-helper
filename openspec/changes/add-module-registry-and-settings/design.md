## Context

Concept §5.13 (module "Productivity and goals": opt-in, off by default, screens/tools/jobs registered through a `ModuleRegistry`, flag checked at start and on the fly, data kept when off, partial toggles), §5.15 (nudge settings table; "change settings by a phrase" with confirmation). Existing code: `lhd::settings` reads `settings.yaml` lazily (re-read when mtime/size changes) into `SettingsFile`; `/v1/settings` exposes only `default_model`; the git backup already copies `settings.yaml` (that is the "synced" part for now).

## Decisions

1. **One change for both items.** Module state lives in settings and the module toggle is the main settings use case; splitting would make each change half-testable.
2. **Shared settings handle.** `Settings` becomes a cheap `Clone` (`Arc` inside) so the threads runner, the temporal engine, the API and the settings tools see one state and one event channel. `ToolEnv` keeps its own handle (it reads the same file).
3. **Schema = Rust types.** `SettingsFile` derives `Serialize` and `Deserialize`; Option fields serialize as `null`. The serialized default document is the list of known keys: a patch key is known when every segment exists in it; below a `null` (optional or free-form value such as `time.prefs`) anything goes and the typed parse decides. Semantic checks (ranges, `HH:MM`, IANA zone, RRULE prefix, model address against providers) run on the patched typed value.
4. **JSON merge patch.** `PATCH /v1/settings` takes RFC 7396; the old body `{"default_model": "..."}` is a valid merge patch, so the desktop app and `lh-client::set_default_model` keep working. The patch is applied to the raw file document (not the effective one), so defaults stay implicit in the file.
5. **Line-preserving YAML edit.** For each changed leaf, a small editor finds the key path in block-style mappings by indentation and replaces the value line (value written as one-line JSON, which is valid YAML), inserts missing keys at the end of their parent block, or removes a key (and parents left empty) for `null`. The result is re-parsed and must equal the expected document; otherwise the file is rewritten from the data (comments lost, logged). Invalid YAML on disk is never overwritten.
6. **Events.** A `tokio::sync::broadcast` channel inside `Settings`. API writes publish with source `api`; a reload noticed on read publishes with source `file` and the keys found by diffing the effective documents. `/v1/settings/events` reads the settings every 2 s while a client listens so file edits are noticed without a background thread.
7. **Restart-required keys** (read once at start): `memory.engine`, `tools.fs.enabled`, `tools.web.enabled`, `tools.shell.enabled`.
8. **Module registry.** `lhd::modules::ModuleRegistry` holds declarations (`ModuleDecl` with parts, screens, jobs) and computes `Active` (enabled modules and parts) from the effective document generically: `modules.<id>.enabled` and `modules.<id>.<part>`. Tools are tagged in the tool registry (`Registry::with_in(module, part, tool)`), so a module crate registers its tools the same way built-in tools are added. The runner computes `Active` at every model call, lists `specs_for(&active)` and validates calls with `check_in`/`execute_in`, so an inactive tool gives an error result naming the module.
9. **Productivity declaration** (no implementation yet): parts `goals`, `weekly_review`; screens `today`, `inbox`, `actions`, `goals` (part goals); jobs `morning_brief`, `weekly_review` (part weekly_review), `goal_nudges` (part goals). The data directory `modules/<id>/` is reserved; the registry never writes there.
10. **Settings tools.** `settings_get {key?}` returns effective JSON. `settings_change {changes: [{key, value}]}` (value `null` = default) is `write` risk with a new `Tool::always_ask()` flag that bypasses thread grants; `prepare` validates the whole change (same path as PATCH) and describes it: `key: old → new`, plus the module's description of screens, jobs and tools for module toggles. Protected prefixes (`tools`, `mcp`, `backup`, `memory.engine`) are refused in `prepare`, so no approval is asked. Both tools are core (not module-scoped): turning the module on must work while it is off.
11. **Nudge schema** under top-level `nudges:` (not inside `modules.productivity`), so the values survive turning the module off and are easy to address (`nudges.tone`). Enums: tone `neutral|supportive|business|coach`, `stalled_frequency` `review_only|weekly|every_3_days|daily`, `action_reminders` `off|at_time|before` with `action_lead_min` (15), channels `app|push|telegram|brief`, `quiet_days` `mon..sun`, `when_ignored` `nothing|suggest_pause`, `reflection.cadence` `framework` or an RRULE (`FREQ=...`), `reflection.format` `short|full`.
12. **CLI values.** `lh settings set` parses the value as YAML unless the current value is a string, in which case the text is taken verbatim (so `21:00` or `chatgpt/gpt-6-luna` are never reinterpreted).

## Risks / Trade-offs

- [Line editor misses an unusual layout (flow maps, anchors)] → verified by re-parse; falls back to a data rewrite instead of corrupting the file.
- [`allow_thread` semantics differ for one tool] → explicit `always_ask` flag, covered by a scenario.
- [Module flag shape differs from the concept's `modules.productivity: true`] → the object form is needed for parts; documented.

## Implementation notes and deviations

Recorded while implementing (2026-12-01).

1. **One change** `add-module-registry-and-settings` instead of the two names in the phase plan.
2. **Module flag shape:** `modules.productivity.enabled` (object with parts), not `modules.productivity: true` as written in the concept.
3. **No module tools yet:** the productivity module declares screens and jobs only; tests register stand-in tools with `Registry::with_in`. Nothing runs jobs (no scheduler); `GET /v1/modules` reports which would be active.
4. **Daemon checks** (`default_model` provider) run under the settings lock; they must not read settings. `default_model` is checked on every patch when set, so a file naming an unconfigured provider blocks unrelated patches until fixed (same message names `default_model`).
5. **Validation scope:** semantic errors are reported only for keys the patch touches, so a bad hand-edited value elsewhere does not block other changes.
6. **Desktop code untouched**; only the wire type grew. The UI still shows only the default model.

## Desktop compatibility

`SettingsView` keeps `default_model` and gains `values` and `restart_required` (both `#[serde(default)]`); the Tauri commands pass the struct through, the UI reads only `default_model`. No desktop code changes.
