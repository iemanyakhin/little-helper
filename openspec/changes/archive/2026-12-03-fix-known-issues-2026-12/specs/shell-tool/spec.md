## ADDED Requirements

### Requirement: Skill scripts in the sandbox
`shell_read` and `shell_run` SHALL pass the installed skills folder (`<data>/skills`, when it exists) as a read exception, so a skill's scripts can be read and run by their absolute path while the rest of the data folder stays unreadable and the skills cannot be changed. Both tool descriptions SHALL say that installed skills are readable.

#### Scenario: Skill scripts run from the installed skills folder
- **WHEN** an installed skill has `scripts/hello.sh` and the model runs it by its absolute path (directly and with `sh`) through `shell_read` and through `shell_run`, also reading `<data>/vault.json` and appending to the script
- **THEN** both runs print the script's output twice, the vault is not printed and the script is unchanged
