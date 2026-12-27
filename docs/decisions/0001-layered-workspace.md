# 0001. Six crates with dependencies pointing inward

Status: accepted. Date: 2026-11-17.

## Context

The project requires that the desktop host, the database, the frontend and the platform adapters can each be replaced without rewriting the others, and that business rules do not live in Tauri commands or in the interface.

## Decision

A Cargo workspace of six crates. Each may depend only on those above it in this list.

| Crate | Holds |
|---|---|
| `cct-domain` | Pure rules: parsers, lossless edits, settings resolution, registry merge, permissions, redaction. No I/O, no async runtime |
| `cct-contracts` | Wire types, the command catalogue, the error type, the TypeScript generator |
| `cct-application` | Use cases, and the ports (traits) the outside world implements. In-memory fakes for tests |
| `cct-infrastructure` | Adapters: files, processes, WSL, SQLite, the system opener |
| `cct-devbridge` | Development-only HTTP server over the same dispatcher. Never shipped |
| `cct-desktop` | The Tauri host: wiring, two commands, capabilities |

The compiler enforces the direction: `domain`, `contracts` and `application` do not list `tauri`, `sqlx` or OS crates as dependencies.

## Alternatives

- **One crate with modules.** Less ceremony, but nothing stops a module from reaching for Tauri or SQLx.
- **More crates, one per feature.** Features here are thin compositions over shared engines; per-feature crates would add build time and dependency wiring for no isolation the module system does not already give.

## Consequences

- Application logic is tested without a window, a database or a real file system (the tests run in a fraction of a second).
- The same backend serves the desktop window and a browser during development.
- A second host (a CLI, a different desktop shell) needs only a new composition root.
- DTOs are mapped to domain types in the application crate; that mapping is the price.
