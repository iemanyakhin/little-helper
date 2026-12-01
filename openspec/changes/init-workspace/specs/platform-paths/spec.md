## Purpose

Defines where Hearth stores its data, configuration and cache on macOS and Linux, so every component and backup agrees on the same locations.

## ADDED Requirements

### Requirement: Per-OS default directories
Hearth SHALL resolve its data, config and cache directories from the operating system's conventions: on macOS under `~/Library/Application Support/Hearth` (data and config) and `~/Library/Caches/Hearth` (cache); on Linux under `$XDG_DATA_HOME/hearth`, `$XDG_CONFIG_HOME/hearth` and `$XDG_CACHE_HOME/hearth`, falling back to `~/.local/share/hearth`, `~/.config/hearth` and `~/.cache/hearth`.

#### Scenario: macOS defaults
- **WHEN** Hearth runs on macOS without `HEARTH_HOME`
- **THEN** the data directory is `~/Library/Application Support/Hearth`
- **AND** the cache directory is `~/Library/Caches/Hearth`

#### Scenario: Linux XDG defaults
- **WHEN** Hearth runs on Linux with `XDG_DATA_HOME=/tmp/xdg-data` and without `HEARTH_HOME`
- **THEN** the data directory is `/tmp/xdg-data/hearth`

### Requirement: Single override for all directories
When the environment variable `HEARTH_HOME` is set to a non-empty path, Hearth SHALL place data in `$HEARTH_HOME/data`, config in `$HEARTH_HOME/config` and cache in `$HEARTH_HOME/cache` on every OS.

#### Scenario: Override used for tests and portable installs
- **WHEN** `HEARTH_HOME=/tmp/h1` is set
- **THEN** the data, config and cache directories are `/tmp/h1/data`, `/tmp/h1/config` and `/tmp/h1/cache`

#### Scenario: Empty override is ignored
- **WHEN** `HEARTH_HOME` is set to an empty string
- **THEN** the per-OS defaults are used

### Requirement: Directories are created on demand
Hearth SHALL create missing directories (including parents) the first time a component needs them, and SHALL report a clear error naming the path when a directory cannot be created or is not writable.

#### Scenario: Fresh machine
- **WHEN** the data directory does not exist and a component requests it
- **THEN** it is created and the component proceeds

#### Scenario: Unwritable location
- **WHEN** the data directory exists but is not writable
- **THEN** the operation fails with an error message that contains the path
