# platform-paths Specification

## Purpose
Defines where Little Helper stores its data, configuration and cache on macOS and Linux, so every component and backup agrees on the same locations.

## Requirements

### Requirement: Per-OS default directories
Little Helper SHALL resolve its data, config and cache directories from the operating system's conventions: on macOS under `~/Library/Application Support/Little Helper` (data and config) and `~/Library/Caches/Little Helper` (cache); on Linux under `$XDG_DATA_HOME/little-helper`, `$XDG_CONFIG_HOME/little-helper` and `$XDG_CACHE_HOME/little-helper`, falling back to `~/.local/share/little-helper`, `~/.config/little-helper` and `~/.cache/little-helper`.

#### Scenario: macOS defaults
- **WHEN** Little Helper runs on macOS without `LH_HOME`
- **THEN** the data directory is `~/Library/Application Support/Little Helper`
- **AND** the cache directory is `~/Library/Caches/Little Helper`

#### Scenario: Linux XDG defaults
- **WHEN** Little Helper runs on Linux with `XDG_DATA_HOME=/tmp/xdg-data` and without `LH_HOME`
- **THEN** the data directory is `/tmp/xdg-data/little-helper`

### Requirement: Single override for all directories
When the environment variable `LH_HOME` is set to a non-empty path, Little Helper SHALL place data in `$LH_HOME/data`, config in `$LH_HOME/config` and cache in `$LH_HOME/cache` on every OS.

#### Scenario: Override used for tests and portable installs
- **WHEN** `LH_HOME=/tmp/h1` is set
- **THEN** the data, config and cache directories are `/tmp/h1/data`, `/tmp/h1/config` and `/tmp/h1/cache`

#### Scenario: Empty override is ignored
- **WHEN** `LH_HOME` is set to an empty string
- **THEN** the per-OS defaults are used

### Requirement: Directories are created on demand
Little Helper SHALL create missing directories (including parents) the first time a component needs them, and SHALL report a clear error naming the path when a directory cannot be created or is not writable.

#### Scenario: Fresh machine
- **WHEN** the data directory does not exist and a component requests it
- **THEN** it is created and the component proceeds

#### Scenario: Unwritable location
- **WHEN** the data directory exists but is not writable
- **THEN** the operation fails with an error message that contains the path
