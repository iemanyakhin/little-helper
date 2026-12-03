## ADDED Requirements

### Requirement: Calendar refresh settings
The settings SHALL have `calendar.refresh_minutes` (default 2: CalDAV poll interval and cache freshness) and `calendar.eventkit_refresh_minutes` (default 15: EventKit cache freshness and fallback re-read), each an integer from 1 to 1440, changeable over `PATCH /v1/settings` without a restart.

#### Scenario: Calendar refresh over the API
- **WHEN** `{"calendar": {"refresh_minutes": 5}}` is patched, and then `{"calendar": {"refresh_minutes": 0}}`
- **THEN** the first is saved and read back as 5 with `eventkit_refresh_minutes` still 15, and the second is rejected as invalid naming `calendar.refresh_minutes`
