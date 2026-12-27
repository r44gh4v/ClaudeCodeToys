# 0012. Local-first: no network use without a choice, no telemetry

Status: accepted. Date: 2026-11-17.

## Context

The app reads a developer's configuration, credentials-adjacent files and session records. Users have to be able to trust that none of it leaves the machine. Today the shipped crates contain no HTTP client and the window's Content Security Policy allows no remote connection, so the app makes no network request at all.

## Decision

1. The app sends nothing about the user, the machine or its use to anyone. There is no analytics, crash reporting or usage reporting.
2. A feature that needs the network (update check, refreshing reference data) gets its own setting, makes no request until the user turns it on, and is listed in the network table of [specs/security-and-privacy.md](../specs/security-and-privacy.md) and in `PRIVACY.md` before it ships.
3. Adding a networking dependency to a shipped crate requires updating that table in the same change. `pnpm layers:check` enforces this.
4. Introducing telemetry of any kind requires a new decision record that replaces this one, a setting that is off by default, and a way for the user to see what would be sent.

## Consequences

- Reference data (settings descriptions, schema) is bundled and can be stale between app releases. The installed CLI's own help keeps flags current regardless.
- No usage data to guide development. Feedback comes through issues.
- The privacy statement can be short and exact.
