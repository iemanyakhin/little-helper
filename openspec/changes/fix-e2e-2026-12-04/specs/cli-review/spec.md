## ADDED Requirements

### Requirement: Continued review says so
`lh review` without `--fresh` that continues an open review SHALL first say the day it was started and that `lh review --fresh` starts over and closes it.

#### Scenario: Continued review says so
- **WHEN** the user runs `lh review` twice, then `lh review --fresh`
- **THEN** only the second output says «Продолжаю обзор, начатый 6 декабря» with `lh review --fresh`
