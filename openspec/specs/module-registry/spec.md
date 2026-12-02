# module-registry Specification

## Purpose
The module registry: optional modules (productivity first) that are off by default, whose tools, screens and jobs follow their state, with partial toggles and data kept when disabled.

## Requirements

### Requirement: Module registry
The daemon SHALL keep a registry of modules. Each module SHALL declare an id, title, description, optional parts, screens, tools and scheduler jobs, each screen, tool and job optionally tied to a part. `GET /v1/modules` SHALL list every module with whether it, each part, screen, tool and job is active now.

#### Scenario: Modules listed
- **WHEN** a client reads `/v1/modules`
- **THEN** the list contains `productivity` with parts `goals` and `weekly_review`, screens `today`, `inbox`, `actions`, `goals` and jobs `morning_brief`, `weekly_review`, `goal_nudges`

### Requirement: Productivity module off by default
The module `productivity` SHALL be disabled unless `modules.productivity.enabled` is true in the settings. While a module is disabled none of its screens, tools or jobs SHALL be active.

#### Scenario: Fresh install
- **WHEN** the daemon starts with no `settings.yaml`
- **THEN** `/v1/modules` shows `productivity` disabled and all its screens and jobs inactive

### Requirement: Module tools follow module state
A tool that belongs to a module SHALL be offered to the model only while the module (and its part, if any) is enabled. The state SHALL be read at every model call, so a change applies to the next call without a restart. A call to such a tool while it is inactive SHALL return an error result without running the tool.

#### Scenario: Tools hidden when off
- **WHEN** the productivity module is off and a turn starts
- **THEN** the model request lists no tool of that module

#### Scenario: Enabled on the fly
- **WHEN** the module is enabled over the API while the daemon runs
- **THEN** the next model call lists the module's tools

#### Scenario: Call to an inactive tool fails
- **WHEN** the module is off and the model calls one of its tools
- **THEN** the tool does not run and the model gets an error result saying the module is off

### Requirement: Off modules named in the prompt
While a module is off, the system prompt of every chat model call SHALL carry one line naming the module, what is unavailable and how to enable it (Settings → Modules or a phrase such as «включи модуль продуктивности»), so the assistant suggests enabling it instead of improvising. No tools SHALL be added for it; the line SHALL be absent while the module is on.

#### Scenario: Off module named in the prompt
- **WHEN** the productivity module is off and the user writes «разбери входящие», then the module is enabled and the user writes it again
- **THEN** the first model request's system prompt says the module «Productivity and goals» is off and how to enable it, and lists none of its tools; the second has no such line

### Requirement: Partial toggles
Each part SHALL be on by default and switchable with `modules.<id>.<part>`. Turning a part off SHALL deactivate only that part's screens, tools and jobs; the rest of the module stays active.

#### Scenario: Goals off
- **WHEN** the productivity module is on and `modules.productivity.goals` is false
- **THEN** the `goals` screen, `goal_nudges` job and goal tools are inactive while `today`, `inbox` and the other tools stay active

### Requirement: Disabling keeps data
Turning a module or part off SHALL only change settings; it SHALL NOT delete or modify the module's data (its directory `modules/<id>/` in the data directory and its database tables), so turning it back on restores everything.

#### Scenario: Disable keeps data
- **WHEN** the module has a file in `modules/productivity/`, and it is disabled and enabled again
- **THEN** the file is unchanged
