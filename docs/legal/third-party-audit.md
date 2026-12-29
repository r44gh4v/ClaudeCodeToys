# Third-party licensing audit

Status: first inventory taken 2026-11-17; plan accepted; the checks run in CI on every pull request. Engineering research, not legal advice.

## Purpose

Know what the project redistributes, under which terms, and meet those terms: in the repository, and in every installer.

## What is redistributed

An installer contains compiled Rust (every crate linked into `cct-desktop`), the built frontend (the npm packages that end up in the bundle, not build tools), fonts, icons and the app's own assets. The Windows installer also carries its own runtime: NSIS (zlib/libpng license, with bzip2 and Common Public License 1.0 compression modules) and Tauri's `nsis_tauri_utils` plugin (MIT OR Apache-2.0). Both are downloaded by the build, so they are not in the repository; their license texts are in `packaging/notices/` and go into the notices of Windows builds. It carries one file that is not open source, Microsoft's WebView2 setup program (see "Bundled assets" below). The repository additionally contains test fixtures and development-only code.

## Inventory, 2026-11-17

Taken with `cargo metadata --locked` and `pnpm licenses list`. Counts cover the whole dependency graph, including build and test dependencies that are not shipped, so they are an upper bound.

### Rust crates (540 third-party)

| License expression | Crates | Notes |
|---|---|---|
| MIT and/or Apache-2.0 (various spellings) | about 470 | Attribution |
| Unicode-3.0 | 18, plus 3 combined with MIT or Apache-2.0 | Attribution; permissive |
| MPL-2.0 | 7 | File-level copyleft. Used unmodified, so the duty is to say where the source is |
| Zlib, alone or as a choice | 21 | Permissive |
| Unlicense or MIT | 12 | Choose MIT |
| BSD-3-Clause, alone or combined | 6 | Attribution |
| ISC | 1 | Attribution |
| Apache-2.0 with LLVM exception, alone or as a choice | 6 | Permissive |
| Apache-2.0 or BSL-1.0 | 2 | Permissive |
| CC0-1.0, MIT-0 or Apache-2.0 | 1 | No conditions under CC0 |
| MIT, Apache-2.0 or LGPL-2.1-or-later (`r-efi`) | 2 | Choose MIT or Apache-2.0 |

No crate is available only under GPL, LGPL or AGPL.

### npm packages (about 250)

| License | Packages | Notes |
|---|---|---|
| MIT | 195 | |
| Apache-2.0, alone or with MIT | 24 | Includes Playwright, used for the browser tests and not shipped |
| ISC | 9 | Includes Lucide icons |
| BSD-2-Clause, BSD-3-Clause | 11 | |
| OFL-1.1 | 4 | The font packages, see below |
| BlueOak-1.0.0 | 4 | Build tooling, not shipped |
| MPL-2.0 | 3 | `lightningcss` (build tooling) and `axe-core` (the accessibility checker used in tests). Neither is shipped |

### Bundled assets

| Asset | Source | License | Duty |
|---|---|---|---|
| Geist, Geist Mono | `@fontsource-variable/geist*` | OFL-1.1 | Ship the license and copyright notice with the fonts; do not sell the fonts alone; keep reserved font names if modified |
| Icons | `@lucide/svelte` | ISC, with some icons derived from Feather under MIT | Attribution |
| App icon | `apps/desktop/app-icon.svg` and the generated sizes under `src-tauri/icons/` | Drawn for this project; `pnpm icons` makes the sizes | Falls under the project license. The knob of the upper switch is a spark with an outline of its own. It is not Anthropic's logo, though it recalls the spark used for Claude: the project claims no right in that sign, and the disclaimer in the README applies |
| Pictures of the app | `docs/images/`, shown in the README; not in any installer | Taken from the project's own interface with its made-up sample data | Falls under the project license |
| Interface components | Generated into `design-system/vendor/` by the shadcn-svelte CLI | MIT | Attribution, since the code is copied into the repository |
| `MicrosoftEdgeWebview2Setup.exe`, the WebView2 Runtime bootstrapper, in the Windows installer only | Microsoft. The Tauri bundler downloads it when the installer is built, over HTTPS with the certificate checked; `installers.yml` then checks that Microsoft signed it. Not in the repository | Microsoft's own terms, not open source. Microsoft's page on [distributing WebView2 apps](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution) offers packaging it with an app | Carried unchanged, never presented as the project's, and named in the notices. It installs the WebView2 runtime, which the app needs for its window, on a computer that has none |

### Anthropic's material

To learn what Claude Code offers, the project read four of Anthropic's reference pages and captured the `--help` output of every command. That text is Anthropic's and has no open license. None of it is in the repository or the app ([decision 0014](../decisions/0014-facts-not-wording.md)):

| Material | Where it is | What the repository holds instead |
|---|---|---|
| Reference pages (settings, environment variables, command line, hooks) | Outside the repository, in the `reference` folder beside it | `crates/application/data/documented-capabilities.json`: names, types, values, defaults, scopes, links. No descriptions. Compiled into the app |
| `--help` output of Claude Code 2.1.322, 60 commands | The same folder | `tests/fixtures/cli-help/2.1.322/`: the same commands, options and value shapes with every description replaced. Tests only |
| Page layout for parser tests | Not needed | `tests/fixtures/docs/`: four short pages written for this project |

`node scripts/check-no-reference-text.mjs` compares the tracked files with the reference folder and reports any run of seven ordinary words they share. It reports none.

### Material under an open license

| Material | Where | License | Duty |
|---|---|---|---|
| Claude Code settings schema from JSON Schema Store | `crates/application/data/claude-code-settings.schema.json`, compiled into the app | Apache-2.0 | Attribution, given in the notices. Its descriptions are the main source of setting descriptions in the app |

## Policy

Allowed without review: MIT, Apache-2.0 (with or without the LLVM exception), BSD-2-Clause, BSD-3-Clause, ISC, Zlib, 0BSD, MIT-0, CC0-1.0, Unlicense, BSL-1.0, Unicode-3.0, Unicode-DFS-2016, OFL-1.1 (fonts), BlueOak-1.0.0. `deny.toml` lists only those a current Rust dependency actually needs for the platforms the app ships on, so that an unused allowance is noticed; adding one from this list needs no further review.

Allowed with a note in this file: MPL-2.0 (unmodified use only).

Not allowed without a decision record: GPL, LGPL, AGPL, SSPL, any "source-available" or non-commercial license, and anything with no license.

## Plan

| Step | What | State |
|---|---|---|
| 1 | Inventory by hand (this document) | Done |
| 2 | `deny.toml` encoding the policy; `cargo deny check` in CI | `deny.toml` written; passes locally and in CI |
| 3 | npm check in CI: fail on a license outside the policy among production dependencies | Done: `scripts/check-npm-licenses.mjs`, run in CI and by `pnpm deps:check` |
| 4 | Generate `THIRD_PARTY_NOTICES` at release from what is actually linked and bundled | Done: `scripts/generate-notices.mjs` (`pnpm notices`). It follows the normal dependencies of `cct-desktop` for one target (or several, with one `--target` each), adds the production npm packages (the fonts' OFL texts among them) and the material listed in `packaging/notices/vendored.json` (the shadcn-svelte components and the SchemaStore schema). Where a package ships no license file of its own, the file names it and its license |
| 5 | Show the notices in the app (an About section) and install them beside the app | Installed beside the app: `pnpm build` uses `apps/desktop/src-tauri/tauri.release.conf.json`, which generates the notices for the target being built and adds `LICENSE.txt`, `NOTICE.txt` and `THIRD_PARTY_NOTICES.txt` to every installer and package, in a `licences` folder of their own among the app's files (on Windows, inside the installation folder). The Microsoft Store package does the same. Each release also carries one `THIRD_PARTY_NOTICES.txt` covering every platform in it. Shown in the app under About |
| 6 | Keep Anthropic's text out: bundled data holds facts only, fixtures are written for the project, a scan checks it | Done. See "Anthropic's material" above |
| 7 | Attribute the SchemaStore schema in the notices and keep it with the shipped data | Done: it lives in `crates/application/data/` |
| 8 | SPDX license identifiers in source files and a REUSE check | Optional, not started |
| 9 | SBOM (CycloneDX) attached to each release | Done: `pnpm release:artifacts` writes `ClaudeCodeToys_<version>.cdx.json` (CycloneDX 1.6) from `cargo metadata` for each platform in the release and the production npm tree, with licenses, the lockfiles' checksums and the dependency graph, and no new dependency. The release workflow attaches it to the draft |

## Rules for contributors

- Adding a dependency means its license must be in the "allowed" list, and the CI check will say so.
- Code copied from elsewhere needs its source and license in the pull request, and a notice if its license requires one.
- Images, fonts and other assets need a recorded source and license in the table above.
- Text from Anthropic's documentation or other proprietary sources is not copied into the repository. That includes help output pasted into a test, a comment or an issue. Describe things in your own words.

## Re-running the inventory

```sh
cargo metadata --format-version 1 --locked   # each package has a `license` field
pnpm --filter @cct/desktop licenses list
```

Repeat before each release and whenever the lockfiles change substantially, until step 2 and step 3 make it automatic.
