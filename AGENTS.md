# AGENTS.md

Working conventions for this repository.

Human contributors start at [CONTRIBUTING.md](CONTRIBUTING.md), which covers setup and review. This file holds the rules of the codebase and applies to people and agents alike.

## What the project is for

A desktop app that lets people see and safely change how Claude Code is set up: easy for a newcomer, complete for an experienced developer. When two designs are otherwise equal, choose the one a newcomer understands without help.

- Discover what Claude Code offers from the installed tool and its references instead of building lists into the app.
- Offer everything that can be changed safely, and keep what the app does not understand.
- Claude Code's own files are the source of truth for its settings. The app's database holds only the app's own data.
- A change that needs a look is shown before it is made, and every change to a configuration file can be undone. A file that does not parse is never overwritten.
- Explain in plain words, with sensible defaults. Label what is experimental, observed or estimated, and never invent an option or a figure.
- Local first: no network use without a choice, no telemetry.
- Keep layers replaceable: the frontend, the desktop host, storage and themes change independently.
- Offer each thing the operations its meaning supports; its owner (built in, user, project, plugin, organisation, CLI) decides which ([specification](docs/specs/extensibility-and-customization.md)).

Not planned for now: running Claude Code sessions inside the app, editing organisation-managed settings, cloud sync or accounts, and third-party plugins for the app itself.

A feature is done when it meets its specification's acceptance criteria, handles errors and invalid input, has tests that pass, has had its security considered, has been looked at on screen, and the documents it makes untrue are updated.

## Layout

| Path | What it is | May depend on |
|---|---|---|
| `crates/domain` (`cct-domain`) | Pure rules: parsers, lossless JSON edits, settings resolution, registry merge, permissions, redaction. No I/O. | nothing in this repo |
| `crates/contracts` (`cct-contracts`) | The IPC contract: DTOs, error type, command catalogue, TypeScript generator. | domain |
| `crates/application` (`cct-application`) | Use cases and ports (traits). In-memory port fakes under `testing`. | domain, contracts |
| `crates/infrastructure` (`cct-infrastructure`) | Real adapters: files, processes, WSL, SQLite, desktop. | domain, contracts, application |
| `crates/devbridge` (`cct-devbridge`) | Dev-only HTTP bridge to the backend. Never shipped. | all of the above |
| `apps/desktop/src-tauri` (`cct-desktop`) | Tauri host. Wiring only. | all of the above |
| `apps/desktop/src` | Svelte 5 frontend. | the generated contract only |
| `tests/fixtures` | Test input written for this project: help screens reduced to their structure, and short pages in the layout of Anthropic's reference. None of Anthropic's wording. | |
| `crates/application/data` | Data compiled into the app: facts read from the reference pages, and the SchemaStore settings schema. | |
| `../reference` (outside the repository) | Anthropic's pages and real `--help` captures. Never committed. Tests that need them skip themselves when the folder is absent. | |

Dependencies point inward. Never add `tauri`, `sqlx` or OS crates to `domain`, `contracts` or `application`.

Frontend folders: `app/` (bootstrap), `layouts/` (shell), `navigation/` (router, page registry, shortcut registry), `design-system/` (tokens, vendored primitives, shared components), `themes/`, `components/` (shared, product-aware), `features/<name>/` (pages), `stores/`, `lib/` (IPC client, queries, helpers). A feature imports from the shared folders and from itself, never from another feature: what two features need moves to `components/` or `lib/`. `pnpm layers:check` enforces this.

## Documents

| When you need | Read |
|---|---|
| Why something is built the way it is | `docs/decisions/` |
| How the app is explained to the person using it (a change of the interface updates it) | `docs/guide/` |
| What a feature must do before it counts as done | `docs/specs/` |
| How the layers fit together | `docs/architecture/overview.md` |
| What a file operation or process may touch | `docs/architecture/security.md` |
| What is tested at each layer and how to run it | `docs/testing/strategy.md` |
| Whether a dependency or asset is allowed | `docs/legal/third-party-audit.md` |
| How a release is built, checked, drafted and published | `docs/distribution/releasing.md` |

A decision that would be expensive to reverse gets a record in `docs/decisions/` in the change that makes it. A feature gets a spec in `docs/specs/` with acceptance criteria.

## Commands

Run from the repository root.

| Task | Command |
|---|---|
| Rust tests | `cargo test --workspace` |
| Time the backend against a large made-up setup ([figures](docs/testing/performance.md)) | `cargo run --release -p cct-devbridge --example perf -- 2000` |
| Rust lint | `cargo clippy --workspace --all-targets -- -D warnings` |
| Rust format | `cargo fmt --all` |
| Frontend type-check | `pnpm check` |
| Frontend tests | `pnpm test` |
| Frontend lint | `pnpm lint` |
| Browser journeys and the accessibility audit (starts its own sample backend, about a quarter of an hour; the first time, run `pnpm --filter @cct/desktop exec playwright install chromium`) | `pnpm e2e` |
| Architecture rules (layers, no network crate, theme contract) | `pnpm layers:check` |
| Dependency licenses and advisories | `pnpm deps:check` (needs `cargo install cargo-deny`) |
| Formatting, lint, types, tests, architecture rules and release script tests in one go (CI also runs `pnpm e2e`, the dependency checks, a secret scan and CodeQL code scanning) | `pnpm verify` |
| Tests of the release scripts (versions, notes, names, checksums, SBOM, templates) and of the documents' links and the guide's names | `pnpm test:scripts` |
| Release installers for this machine's platform, with the license texts inside | `pnpm build` (Windows: the per-user installer in `<target>/release/bundle/nsis/`) |
| Try the Windows installer in Windows Sandbox: install, start, channel, uninstall, what remains | `pnpm release:try` (add `-- --channel winget` to try the winget switch) |
| Gather a release into `release/<version>/`: renamed installers, `SHA256SUMS`, notices, SBOM, notes. Refuses when the versions disagree | `pnpm release:artifacts` |
| Fill the winget and AUR templates from a published release (no network): the published `SHA256SUMS` in a folder, and the address the files are downloaded from | `pnpm release:manifests -- --release <folder> --base-url <download address>` |
| Microsoft Store test package (Windows, needs the Windows SDK) | `pnpm package:msix:test`, then `pnpm package:msix:try` to run it in Windows Sandbox |
| Run the app against throwaway folders | set `CLAUDE_CONFIG_DIR` (Claude Code's files) and `CCT_DATA_DIR` (the app's own data) before starting it |
| Drive the real window from a script (debug build, Windows) | start it with `CCT_WEBVIEW_DEBUG_PORT=9333`, then attach over the Chrome DevTools protocol |
| Regenerate TypeScript contract | `pnpm contracts` |
| Rebuild the bundled facts from the reference pages (a new setting then needs a title and a sentence in `crates/application/data/setting-texts.json`) | `cargo run -p cct-application --bin reference-data -- documented` |
| Rebuild the help fixtures from real captures | `cargo run -p cct-application --bin reference-data -- help` |
| Check that no reference wording is in the repository | `pnpm reference:check` |
| Regenerate design-system index | `node apps/desktop/scripts/gen-design-index.mjs` |
| Desktop app (dev) | `pnpm dev` |
| UI in a browser, sample data | `cargo run -p cct-devbridge -- --fake` (add `--windows` for a sample Windows computer) then `pnpm dev:web` |
| UI in a browser, this machine | `pnpm dev:bridge` then `pnpm dev:web` |

Windows needs the Visual Studio C++ Build Tools. Linux needs the Tauri WebKitGTK packages.

## Rules that are easy to break

- **Contract changes.** Edit `crates/contracts`, run `pnpm contracts`, commit the generated file. A test fails when the committed bindings are stale. Adding a command to `define_api!` makes the compiler demand its handler.
- **The frontend never calls `invoke`.** It uses `backend.call(...)` or `useCommand(...)` from `@/lib/ipc` and `@/lib/query`.
- **All config writes go through `changes.apply`** (frontend) and therefore `ConfigService` (backend): preview, review when risky, backup, atomic write, history. Do not add another write path.
- **File access goes through `policy::check_access`.** New kinds of files need a policy rule and a test, not a bypass. The app's own files in its data folder (document templates, downloaded reference information) go through the `AppFiles` port instead, by a relative path of plain names only. The one other way a file is written is an export, through the `FileSaver` port: the desktop host shows the system's save dialog and writes only where the user points. The interface suggests a file name, never a folder.
- **A look is tokens.** The app ships one theme, `standard`, in light and dark ([decision 0017](docs/decisions/0017-one-theme.md)). A new token goes into `tokens.css` (with a default, or assigned by every theme) and into the test look `apps/desktop/tests/e2e/probe/theme.css`, or `pnpm layers:check` fails. A colour, radius, typeface or shadow that does not come from a token fails `theme-probe.spec.ts`.
- **Processes get argument vectors.** No shell strings. The one kind of script is a constant in the source, run inside a WSL distribution (`infrastructure/src/wsl.rs`, and in `process.rs` the ones that enter a run's folder and end its processes): what varies reaches it as positional arguments or standard input, never as part of its text, and every change to it is reviewed. Commands run on the user's behalf must pass `check_manage_args`.
- **Quiet text with a token, not with opacity.** `text-fg-muted` or `text-fg-subtle`; `opacity-*` on text fails contrast. After changing tokens, themes or shared components, run the accessibility audit (`docs/testing/accessibility.md`).
- **No colour literals or theme names in features.** Use semantic utilities (`bg-surface`, `text-fg-muted`, `rounded-control`). Tailwind's default palette is removed on purpose.
- **Vendored components** under `design-system/vendor` are generated by the shadcn-svelte CLI. Restyle through tokens, not by editing them. Import from `@/design-system`.
- **Nothing is hardcoded about Claude Code's options.** Flags, settings and variables come from the registry. Presentation hints only (essentials, security sensitivity) live in `registry/overlay.rs`.
- **All four platforms matter equally**: Windows, macOS, Linux, WSL. Add platform code with tests for each path, and say which ones were actually run.
- **Secrets.** Never read `.credentials.json`. From `~/.claude.json` take only the named keys a service needs, and never pass on the rest. Anything shown, logged, stored in history summaries or exported goes through `redaction`; the one exception is the confirmed copy of an earlier version from History, which is the user's own file as it was.
- **Trial runs never touch a real setup.** Anything that saves is run against throwaway folders; installers are tried in Windows Sandbox.
- **Ownership.** Built-in, plugin-provided, managed and CLI-owned things are read-only. The backend refuses the change; the frontend hiding a button is presentation, not protection.
- **No network by default.** The shipped crates have no HTTP client. Adding one needs a user-facing setting that is off until chosen, and a row in the network table of `docs/specs/security-and-privacy.md` and in `PRIVACY.md`, in the same change.
- **Updates read the install channel.** Any update logic takes its policy from `app_info`; package-manager installs never self-update.
- **Third-party material.** A new dependency must carry a license the audit allows. Assets and copied code get their source and license recorded. No Anthropic logo is used. The app's icon is the project's own drawing; what it recalls is recorded in the audit.
- **Facts, not wording.** Nothing Anthropic wrote goes into the repository: no documentation text, no help output, not in a fixture, a test string or a comment. Keep names, types, values and links, and describe things in your own words. Run `pnpm reference:check` before a change that touches fixtures, bundled data or documents about Claude Code.
- **Public claims match what has been run.** Say "supported" only for what has been installed and used on that platform. The table under Platforms in `README.md` records what has been run; change it in the change that changes the fact.
- **Naming the owner.** The copyright line is the one in `NOTICE`. Everywhere else the owner is `r44gh4v`: maintainer, publisher, identifiers. This is a personal project; do not add a company, a postal address, an email address or a jurisdiction.
- **One version everywhere.** Every release channel carries the same version number, held in `Cargo.toml`, `package.json` and `tauri.conf.json`. No channel gets its own numbering.

## Style

- Rust: edition 2024, `unsafe` forbidden, no `unwrap` outside tests, errors as `thiserror` enums mapped to `ApiError` at the boundary.
- TypeScript: strict, no `any`. Svelte 5 runes only.
- Comments explain why. User-facing text is plain language, sentence case, no jargon without explanation.
- Tests use the fixtures in `tests/fixtures`. Do not weaken or skip a failing test; fix the cause. A test may skip itself only when it needs the reference folder and the folder is absent.

## Commits

Small, logical, imperative subject line. Never commit secrets or the dev database. Releasing and submitting packages are done by a maintainer. Every commit carries a `Signed-off-by` line (`git commit -s`).
