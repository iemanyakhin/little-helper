## ADDED Requirements

### Requirement: EventKit through a helper process
On macOS EventKit SHALL be read through a helper process (`/usr/bin/osascript` running JavaScript for Automation) that prints JSON, so the workspace has no `unsafe` code and `lh-platform` forbids it. Change notifications SHALL come from a long-lived helper with its own run loop, restarted when it exits; the helper SHALL exit when the daemon is gone. `lhd` SHALL NOT need to serve its main run loop (this replaces «Main run loop on macOS» of change fix-known-issues-2026-12).

#### Scenario: EventKit read through the helper keeps every field
- **WHEN** the helper answers with an event with time zone, status, availability, recurrence and attendees (one with a `MAILTO:` URL, one with a blank name, one with a non-mail URL)
- **THEN** the parsed event has the same fields, the email lowercased without the scheme, and asking for calendars none of which is visible is an error

#### Scenario: No unsafe code in the workspace
- **WHEN** the workspace is built
- **THEN** every crate, `lh-platform` included, has `unsafe_code` forbidden
