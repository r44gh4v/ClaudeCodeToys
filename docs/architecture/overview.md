# Architecture overview

Status: describes the code as built. Reasons and alternatives are in the [decision records](../decisions/README.md).

## 1. Shape

One local desktop application. Dependencies point inward only.

```text
┌──────────────────────────── apps/desktop/src (Svelte 5) ─────────────────────────────┐
│ features/*  →  design-system, themes, components, stores, lib/ipc (typed client)     │
└───────────────────────────────────────┬──────────────────────────────────────────────┘
                                        │  IPC contract (generated TypeScript)
┌───────────────────────────────────────┴──────────────────────────────────────────────┐
│ apps/desktop/src-tauri   cct-desktop         Tauri host: two commands, wiring        │
│ crates/devbridge         cct-devbridge       development only: same dispatcher, HTTP │
├───────────────────────────────────────────────────────────────────────────────────────┤
│ crates/infrastructure    cct-infrastructure  adapters: files, processes, WSL, SQLite │
├───────────────────────────────────────────────────────────────────────────────────────┤
│ crates/application       cct-application     use cases, ports, file policy           │
├───────────────────────────────────────────────────────────────────────────────────────┤
│ crates/contracts         cct-contracts       wire types, command catalogue, errors   │
├───────────────────────────────────────────────────────────────────────────────────────┤
│ crates/domain            cct-domain          pure rules and parsers                  │
└───────────────────────────────────────────────────────────────────────────────────────┘
```

| Crate | May depend on | Must never depend on |
|---|---|---|
| `cct-domain` | serde and small utility crates | tauri, sqlx, an async runtime, any `cct-*` |
| `cct-contracts` | `cct-domain`, serde, ts-rs | tauri, sqlx, `cct-application`, `cct-infrastructure` |
| `cct-application` | `cct-domain`, `cct-contracts` | tauri, sqlx, `cct-infrastructure` |
| `cct-infrastructure` | the three above, sqlx, tokio, OS crates | tauri |
| `cct-desktop`, `cct-devbridge` | everything | each other |

`Cargo.toml` enforces this for Rust, and `scripts/check-layers.mjs` (`pnpm layers:check`) checks it together with the frontend rules in section 4.

## 2. Backend

### 2.1 Domain

Strings and values in, values out. No I/O.

| Module | Responsibility |
|---|---|
| `environment`, `pathutil`, `scope` | Environment ids, path arithmetic for either path style, configuration scopes and where their files are |
| `jsondoc` | Lossless edits on a JSON syntax tree, verified against a plain-value edit |
| `frontmatter`, `documents` | Markdown with frontmatter; document kinds (skill, command, agent, output style, rule, instruction file), their fields, validation and templates |
| `settings` | Merging scope layers into effective values with the source of each |
| `cli_help`, `docs_catalog`, `schema` | Parsers for help output, reference pages and the settings schema. `cli_help::scrub_help` reduces a help capture to its structure |
| `registry` | The capability model, provider output conversion, merge by priority, snapshot diff, presentation overlay, and `DocumentedCapabilities`: what the reference pages establish, as facts without their wording |
| `permissions`, `security` | Rule analysis and explanation; whether a settings change weakens protection |
| `redaction` | Finding and masking secrets |
| `textdiff`, `usage` | Line diffs; digesting session records into token totals |
| `appdata` | Which paths inside the app's data folder are acceptable |
| `ownership` | Who a listed thing belongs to, and what that allows |
| `distribution` | The install channel and what it allows |
| `preferences`, `history`, `skill_files` | The shapes of stored preferences, history retention, and what may move with a skill folder |

### 2.2 Application

**Ports** (traits implemented outside): `EnvFs`, `ProcessRunner` with `OutputSink`, `EnvironmentProbe`, `Clock`, `IdGen`, `SystemOpener`, `FileSaver` (the system's save dialog, for exports), `AppFiles` (the app's own files in its data folder: list, read, write, remove, by relative path only), and the repositories `HistoryRepo`, `PrefRepo`, `ProjectRepo`, `RegistryRepo`, `ProfileRepo`.

**Services**: `environments`, `config` (the write path), `history`, `policy` (file access), `settings`, `registry`, `projects`, `cli` (command composer), `documents`, `hooks`, `mcp`, `plugins`, `usage`, `conversations`, `profiles`, `preferences`, `reference` (the downloaded reference information), `diagnostics`, `templates` (document templates). `api::AppApi` implements the contract's `ApiHandler` by delegating to them, and holds the allow-list for `claude` management commands.

The app's data folder holds the database and the app's own files beside it, such as `templates/<kind>/<name>.md`. Those files are not Claude Code configuration, so they do not go through `ConfigService` and its history; `AppFiles` is the only way to them.

`testing` provides in-memory implementations of every port. Application tests and the development bridge's sample-data mode use them.

### 2.3 Infrastructure

`fs` (host files; WSL read through the network path and written from inside Linux), `process` (argument vectors, timeouts, ending what a program started, output size caps, streaming), `probe` (operating system facts, WSL distributions, where `claude` is), `sqlite` (repositories and embedded migrations), `system` (clock, ids, opener), `appfiles` (`DataDirFiles`: the app's own files under the data folder, which `CCT_DATA_DIR` moves; a link inside the folder is not followed). `build_ports(data_dir)` assembles them, with the database at `data_dir/claudecodetoys.db`. The save dialog needs a window, so the desktop host supplies that one port itself; everywhere else it reports that it is unavailable.

### 2.4 Hosts

`cct-desktop` builds the ports, creates `AppApi`, and exposes `cct_call` and `cct_stream`. Its capability file grants the window the core defaults, those two commands and the open-folder dialog. `cct-devbridge` serves the same dispatcher over HTTP on the loopback address for interface work in a browser; it is never part of an installer.

## 3. Cross-cutting designs

### 3.1 Environments

Every operation names an environment (`host` or `wsl:<distribution>`) and a path as that environment sees it. No feature knows which kind it is using. [Decision 0003](../decisions/0003-environments-and-wsl.md).

### 3.2 The write path

```text
preview:  load (policy check, revision) → plan edits → validate → assess risk → diff + warnings
commit:   revision still current? else Conflict
          risky and not confirmed? → ConfirmationRequired
          record history (before and after) → atomic write
restore:  a history entry applied through the same path
```

A file that does not parse is never written. [Decisions 0004](../decisions/0004-lossless-config-edits.md) and [0005](../decisions/0005-single-write-path.md).

### 3.3 File access policy

`policy::check_access` answers read-write, read-only or blocked for a path in an environment, and runs on both the requested and the resolved path. The table is in [security.md](security.md).

### 3.4 Capability registry

```text
help crawl ─┐
reference ──┤
schema ─────┼─► merge by priority ─► snapshot per environment and CLI version ─► diff ─► change notices
observed ───┘                                  │
                                               └─► overlay adds presentation hints only
```

Entries carry kind, name, description, value type, scopes, version, deprecation, sources and confidence. The interface renders from them. [Decision 0006](../decisions/0006-discovered-capabilities.md).

### 3.5 Database

SQLite through SQLx, for app-owned data only. Claude Code's files remain the source of truth for configuration.

| Table | Contents |
|---|---|
| `preferences` | Key to JSON value |
| `projects` | Registered projects per environment |
| `change_history` | Every change the app made: file, scope, feature, redacted summary, before and after content, permission bits where a file was deleted or created, and the batch an entry belongs to when one operation changed several files. Kept until the user deletes it or for the retention they chose (`HistoryRepo::purge`) |
| `registry_snapshots`, `registry_changes` | Discovered capabilities per version, and differences between versions |
| `profiles` | Named sets of settings |

Migrations are embedded. Before an upgrade of an existing database the file is copied.

### 3.6 Errors

One wire type: a code, a user-safe message, optional detail. Codes: `NotFound`, `InvalidInput`, `Conflict`, `MalformedFile`, `PermissionDenied`, `EnvUnavailable`, `CliNotFound`, `ProcessFailed`, `Timeout`, `Cancelled`, `Unsupported`, `SecurityBlocked`, `ConfirmationRequired`, `Internal`. The frontend branches on the code, never on the text.

## 4. Frontend

```text
app/            bootstrap and root component
navigation/     hash router; page registry built from features/**/*Page.svelte; shortcut registry; the Overview's sections
layouts/        AppShell (runs shortcuts; a drawer replaces the sidebar in a narrow window), Sidebar, TopBar, CommandPalette, ReviewDialog, RunDialog
design-system/  tokens, vendored primitives, composed components, generated index
themes/         registry, appearance state, contrast pairs, the one theme in its own folder
components/     shared product components: raw file editor, scope picker, value editors, key combinations, lists arranged by hand
features/<x>/   one folder per page
stores/         session (environment, project), context, changes (the save path), runner, preferences (shortcuts and layouts), platform
lib/            IPC client and generated contract, query helpers, formatting, key combinations, ordering, reading stored preferences
```

Rules:

- A feature imports from `design-system`, `components`, `stores`, `lib` and its own folder. Not from another feature.
- Only `lib/ipc` talks to the backend. Features call `backend.call` or `useCommand`.
- Every save goes through `changes.apply`. Every streamed `claude` command goes through `runner.run`.
- No business rules in the frontend. It shows what the backend validated.
- Features use semantic utilities only. [Decision 0007](../decisions/0007-theming-by-semantic-tokens.md), [theme spec](../specs/theme-and-design-system.md).

## 5. IPC contract

Declared once in `crates/contracts/src/api.rs`; TypeScript generated and committed; a test fails on drift. Request and response through `cct_call`; ordered process output through `cct_stream` and a channel. There are no backend-to-frontend events yet: the interface refetches after its own writes. `CONTRACT_VERSION` is exposed by `app_info`. [Decision 0002](../decisions/0002-typed-ipc.md).

## 6. Cross-cutting additions

What has been added across layers, and what is planned.

| Change | Layer | State and reason |
|---|---|---|
| Install channel and update policy as a domain function, read by an infrastructure adapter, exposed in `app_info` | domain, infrastructure, contract | Done. So no update code can exist without it ([decision 0011](../decisions/0011-install-channel-aware-updates.md)) |
| An `Ownership` value on every listed entity | contract, application | Done, except for plugins. One model for "whose is this and may I change it" ([extensibility spec](../specs/extensibility-and-customization.md)) |
| Delete, rename and duplicate as operations of the write path | application | Done, skill folders included. The write path handles edits only; removing or moving a file must get the same history and review |
| Import and export as preview-then-commit operations with redaction | application | Done for profiles, preferences, documents, hooks and MCP servers. Reuses the review flow or a preview; nothing imported is applied directly |
| An action registry in the frontend, read by the command palette and the shortcut editor | frontend | Done: `navigation/shortcuts.ts`; the shell runs it, search and the Settings page read it |
| Preference keys for shortcuts, sidebar and dashboard | frontend, existing repository | Done, with `projects.order`; their shape is checked in the domain when stored ([settings spec](../specs/features/app-settings.md)) |
| A network port, added only with the first feature that needs it, with its setting | application, infrastructure | Not built: the one kind of request the app makes itself runs `curl` ([decisions 0012](../decisions/0012-local-first-no-telemetry.md) and [0015](../decisions/0015-reference-download-with-curl.md)) |
| Layer check script and CI | tooling | Done: the script runs locally and in CI, on every pull request |
| Shipped reference data kept apart from test fixtures | application | Done: `crates/application/data/` holds the settings schema and the facts read from the reference pages |

Not built: file watching with change events. Reference data can be downloaded again at run time, when the user turns that on ([decision 0015](../decisions/0015-reference-download-with-curl.md)).

## 7. Testing layers

What each layer covers and how to run it: [testing strategy](../testing/strategy.md).

| Layer | Tooling | State |
|---|---|---|
| Domain | `cargo test`, fixtures written for the project | In place |
| Application | `cargo test`, in-memory ports | In place |
| Infrastructure | `cargo test`, temporary folders, a real SQLite file | In place |
| Contract | Regenerate and compare | In place |
| Frontend unit | Vitest, Testing Library | In place |
| Browser journeys | Playwright against the sample-data bridge | In place, with the accessibility audit of every page and dialog in light and dark (`pnpm e2e`) |
| Desktop end to end | `node:test`; Playwright attached to the web view on Windows, WebDriver on Linux ([details](../testing/desktop.md)) | In place on Windows and Linux; on macOS only start and quit |
