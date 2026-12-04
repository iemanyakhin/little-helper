# Design: fix-calendar-access

## TCC identity of lhd

`lhd` is a bare Mach-O with an embedded Info.plist, signed with the «Little Helper Dev» identity (designated requirement `identifier "dev.littlehelper.lhd" and certificate leaf = H"…"`). tccd identifies it by path (`TCCDAccessIdentity … type: 1`). For the osascript helper the subject is still `lhd` as the responsible process. So:

- rebuilds keep the grant, because the pinned path is fixed and the DR stays the same across builds signed with the same certificate;
- a new service path (the move from `target/debug/lhd` to `<data>/bin/lhd`, or another data directory) is a new client, `not_determined`;
- the daemon never asks on its own (spec: «EventKit access only on explicit connect»), so `connect` must be able to ask again.

## Connect on an existing account

`status` is read first. `not_determined` leads to `request_access` (one dialog). The account is kept if access is full afterwards: calendars are refreshed (`replace_calendars`), cached windows dropped, `last_error` cleared. The calendar selection lives in the calendar rows and stays unless the refresh drops a calendar. A refused request answers `permission_denied` with the hint, so an existing account with `denied` now gets 403 instead of 409.

## Doctor

`lh` does not query EventKit itself, because its own TCC identity differs from the daemon's. It asks `GET /v1/calendar/access`. The check warns only when an EventKit account is connected and access is not full. An older daemon (unknown route) gives `ok` with «update it».
