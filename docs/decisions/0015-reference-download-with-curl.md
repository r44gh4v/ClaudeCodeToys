# 0015. Reference information is downloaded with the system's curl, when the user asks

Status: accepted. Date: 2026-12-27.

## Context

The facts about settings, variables, flags and hook events ship with the app and go stale between releases. [Decision 0012](0012-local-first-no-telemetry.md) allows a network feature that is off until chosen.

## Decision

1. A setting, off by default, allows downloading. A download happens only when the user presses Update.
2. The addresses are fixed: four reference pages and the settings schema. https only, no redirects, bounded time and size.
3. The request is made by the system's `curl`, run with an argument vector. The app links no network or TLS code.
4. Only facts are kept ([decision 0014](0014-facts-not-wording.md)). All five must arrive and read properly, or nothing changes. A copy older than the one the app ships with is ignored, and turning the setting off deletes it.

## Alternatives

- **An HTTP client crate.** Adds a TLS stack to every build and its security updates to the project, for five requests made rarely.
- **Fetching from the window.** Would open the Content Security Policy to remote hosts.
- **Only shipping newer data in new releases.** Still the default.

## Consequences

- A system without `curl` cannot download and is told so; everything else works.
- `curl` uses the system's certificates and proxy variables.
- A change in the pages' layout is reported rather than half read, until a release teaches the parser the new one.
