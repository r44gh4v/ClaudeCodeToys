# Testing strategy

What is tested at each layer, with what, and how to run it.

## Layers

| Layer | What it proves | Tooling | Where | Run |
|---|---|---|---|---|
| Domain | Parsers, lossless edits, settings resolution, registry merge and diff, permissions analysis, redaction, install channel. Pure functions, strings in and values out | `cargo test` | `crates/domain/src/**` (tests beside the code) | `cargo test -p cct-domain` |
| Application | Use cases end to end against in-memory ports: the safe-write path, history and restore, file policy, discovery, documents, MCP, plugins, profiles, diagnostics | `cargo test`, `tokio` | `crates/application/src/pipeline_tests.rs`, `feature_tests.rs` | `cargo test -p cct-application` |
| Infrastructure | Real adapters against temporary folders and a real SQLite file: atomic writes, processes, WSL command building, migrations | `cargo test`, `tempfile` | `crates/infrastructure/src/**` | `cargo test -p cct-infrastructure` |
| Contract | The committed TypeScript matches what the Rust contract generates; every command round-trips | `cargo test` | `crates/contracts/src/**` | `cargo test -p cct-contracts` |
| Frontend units | Value-editor mapping, formatting, the first-run decision, key combinations, the shortcut registry, saved orders and layouts, and the shortcut editor as a component (Testing Library) | Vitest | `apps/desktop/src/**/*.test.ts` | `pnpm test` |
| Browser journeys | The main user journeys, through the real interface and the real backend code on sample data, checked against what the backend holds afterwards. `windows.spec.ts` runs against a sample Windows computer (`cct-devbridge --fake --windows`); the rest against a Linux one | Playwright | `apps/desktop/tests/e2e/` | `pnpm e2e` |
| Accessibility | WCAG A and AA rules on every page, and on the dialogs, menus and forms that open later, in light and dark | axe, run by Playwright | `apps/desktop/tests/e2e/accessibility.spec.ts`, `accessibility-dialogs.spec.ts`, `tests/a11y/audit-in-page.js` | `pnpm e2e` ([details](accessibility.md)) |
| Keyboard, small windows, less motion | Every page, form, dialog, menu and list: usable without a mouse, whole in the smallest window and at 200% zoom, still when less motion is asked for | Playwright | `apps/desktop/tests/e2e/keyboard-*.spec.ts`, `small-window.spec.ts`, `motion.spec.ts` | `pnpm e2e` ([details](accessibility.md)) |
| Architecture | Crate direction, no HTTP client in the shipped app of any system, feature isolation, no colour literals outside the design system, theme token contract (including the test look) | A script | `scripts/check-layers.mjs` | `pnpm layers:check` |
| Dependencies | Licenses within policy, no known vulnerabilities, sources | `cargo deny`, `pnpm audit` | `deny.toml` | `pnpm deps:check` |
| Code scanning | Known weakness patterns in the app, the workflows and the scripts that build a release; tests and developer scripts are left out | CodeQL (`security-extended`) | `.github/codeql/config.yml` | The CodeQL workflow, on pull requests, `main` and weekly |
| Reference wording | Nothing Anthropic wrote is in the tracked files | A script | `scripts/check-no-reference-text.mjs` | `pnpm reference:check` (needs the reference folder) |
| Release scripts | One version everywhere, notes taken from the changelog, artifact names, `SHA256SUMS`, the SBOM, filled templates, and whether a commit may be released, from made-up answers of GitHub. Pure helpers, text in and text out | Node's test runner | `scripts/lib/*.test.mjs` | `pnpm test:scripts` |
| Release workflows | The draft job's own shell lines refuse made-up files that differ from what was gathered; jobs take files by upload id; code scanning leaves out nothing that builds a release | Node's test runner, with `bash` (Git's on Windows) | `scripts/lib/workflows.test.mjs` | `pnpm test:scripts` |
| Documents | Links between documents and to files lead somewhere; the pages and buttons the user guide writes in bold are in the interface's source; the guide's start page leads to every page of it | Node's test runner | `scripts/lib/docs.test.mjs` | `pnpm test:scripts` |
| Security documents | Every operation of the contract has a row in `architecture/security-operations.md`, and every test that page and the security requirements name exists | Node's test runner | `scripts/lib/security-docs.test.mjs` | `pnpm test:scripts` |
| The real Claude Code | What the app assumes of the current Claude Code, on Windows, macOS and Linux: its help, files, commands, sessions and updates | `node:test`, driving the backend through the development bridge | `apps/desktop/tests/claude-code/` | The Claude Code workflow ([details](claude-code.md)) |
| The real app | The window on each system against throwaway folders: saves and their undo, unsaved text, running commands, dialogs, data folders | `node:test`, driving the web view | `apps/desktop/tests/desktop/` | The Desktop workflow ([details](desktop.md)) |
| Windows installer | A silent per-user install, the app starting and reporting its install channel, a second install over the first, a silent uninstall and what it leaves, inside Windows Sandbox | A script | `scripts/try-installer-in-sandbox.mjs` | `pnpm release:try` after `pnpm build` (Windows, by hand) |
| Installers on GitHub | Each installer installs, starts and removes on its system, and puts the license texts in their folder. On Windows also: the uninstaller's "Delete the application data" with its window and silently, with folder links in the data, the app running and a file that cannot be removed; and an installation into a folder that holds other files | Scripts | `.github/workflows/installers.yml`, `scripts/ci/` | On pull requests that touch packaging, and as part of a release |

`pnpm verify` runs the Rust and frontend checks and the release script tests. `pnpm e2e` is separate because it starts servers and takes about a quarter of an hour.

## How the browser journeys stay safe

They save, delete and restore, so they must never reach a real machine.

- Playwright starts its own backend with `--fake` on port 1431 and its own dev server on port 1430, with its own handoff file, and a second pair on ports 1433 and 1432 for the Windows sample (`--fake --windows`). A developer's running session on the usual ports is neither used nor disturbed.
- The fixture asks the backend for its version before every test and refuses to run unless it is the sample-data build.
- The sample backend keeps everything in memory. One instance serves the whole run, so tests take turns (one worker) and each starts by resetting the session.
- It is started with `--channel direct`, so it says it came from the downloadable installer and the About section shows what those users see. `cargo run -p cct-devbridge -- --fake --channel <name>` shows any other channel in a browser.

## Fixtures

`tests/fixtures/` holds input written for the project: help screens reduced to their structure, and short pages in the layout of Anthropic's reference. Tests that need Anthropic's real pages or real `--help` captures read them from a `reference` folder outside the repository and skip themselves when it is absent ([decision 0014](../decisions/0014-facts-not-wording.md)).

## Quitting the desktop app (Windows, checked by hand on 2026-12-11)

A debug build was started against throwaway folders (`CLAUDE_CONFIG_DIR`, `CCT_DATA_DIR`) and asked to quit in four ways. After each, the app's process and every WebView2 process started for it (found by their data folder) were checked six seconds later.

| How it was asked to quit | Result |
|---|---|
| The Close button on the title bar, pressed through UI Automation | Process and web view exited |
| `taskkill /PID <pid>` without `/F` | Process and web view exited |
| The taskbar's "Close window" (`WM_SYSCOMMAND` with `SC_CLOSE`) | Process and web view exited |
| The messages of a session end (`WM_QUERYENDSESSION`, then `WM_ENDSESSION` saying the session ends), sent by hand | The app agreed and kept running. In a real sign-out or shutdown Windows ends the process once those messages are answered, so nothing is left; sent by hand, no such end follows |

A debug build also opens a console window; a tool that picks a window by process can find two, and should target the one titled ClaudeCodeToys.

## What is not tested yet

| Gap | Plan |
|---|---|
| The real desktop window | Tried by script on GitHub's machines ([details](desktop.md)); looks, real focus changes made by hand and screen readers are not |
| macOS and native Linux | CI runs the Rust tests on every pull request, the Unix-only ones included, and the [desktop trials](desktop.md) start the app. Nothing has been run by hand |
| Frontend components in isolation | Where a journey cannot reach a state cheaply: for example the shortcut editor, the list and value editors, the database notice and the shared pieces for copying, errors, differences and ordering. The pages are covered by the journeys |
| Expanded rows, tooltips and hover states under axe | Not automated; pages, dialogs, menus and late-opening forms are. Button hover contrast has its own browser test |
| Installers | The `installers.yml` workflow installs, starts and removes each installer on throwaway machines. By hand only the Windows installer and the Microsoft Store test package have been tried, in Windows Sandbox (`pnpm release:try`, `pnpm package:msix:try`). Installing on a computer without the WebView2 runtime has never been tried |
| Performance | The backend and the long pages are measured with large made-up data ([performance.md](performance.md)). The real window's start time, memory and idle processor use are recorded by a desktop trial; a release build on a person's computer has not been measured |

## Tests against a real WSL distribution

On Windows with WSL, `cargo test -p cct-infrastructure --test wsl_files -- --ignored --nocapture --test-threads=1` saves files and follows links inside the distribution named by `CCT_TEST_WSL_DISTRO` (default `Ubuntu`), and prints how long changes take. `--test processes -- --ignored` does the same for ending processes. They work in folders of their own below `~/cct-trial` and remove them; no real configuration is read or changed. The save and link scripts themselves also run under `sh`, `dash` and BusyBox (where installed) in the ordinary tests on Linux.

## Rules

- A failing test is fixed at its cause, never skipped or weakened. A test may skip itself only when it needs the reference folder and the folder is absent.
- A journey that passes only when tried again is failing. On CI a failed journey is tried once more, to tell the two apart, and the run fails either way (`failOnFlakyTests`). No fixed waits: a journey waits for what it needs to see.
- A bug found by hand gets a test before or with its fix.
- New behaviour comes with a test at the lowest layer that can show it, and a journey when a user would notice it.
