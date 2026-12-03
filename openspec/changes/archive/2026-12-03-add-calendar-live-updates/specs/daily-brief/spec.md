## ADDED Requirements

### Requirement: Fresh calendar for scheduled briefs
The scheduled brief and the Telegram `/brief` SHALL read the day's calendar from the sources, not the cache, including the blind-store retry; a source that still fails gives the cached events marked stale as before.

#### Scenario: Scheduled brief bypasses the cache
- **GIVEN** today's calendar was read a minute ago and an event was added since
- **WHEN** the scheduled brief is built
- **THEN** the brief lists the new event
