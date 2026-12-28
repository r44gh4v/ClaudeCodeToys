# Decision records

One file per decision that would be expensive to reverse or that a newcomer would question. Each says what was decided, why, what else was considered and what follows from it. A record is never rewritten to change its decision: write a new one that replaces it and mark the old one "replaced by".

| # | Decision | Status |
|---|---|---|
| [0001](0001-layered-workspace.md) | Six crates with dependencies pointing inward | Accepted |
| [0002](0002-typed-ipc.md) | Typed IPC generated with ts-rs, carried by two Tauri commands | Accepted |
| [0003](0003-environments-and-wsl.md) | Everything addressed as environment plus path; WSL written from inside Linux | Accepted |
| [0004](0004-lossless-config-edits.md) | Configuration edits on a syntax tree, verified, with a flagged fallback | Accepted |
| [0005](0005-single-write-path.md) | One write path; history stores content; no file locks | Accepted |
| [0006](0006-discovered-capabilities.md) | Settings and flags are discovered, never listed by hand | Accepted |
| [0007](0007-theming-by-semantic-tokens.md) | Themes assign semantic tokens selected by attributes on the root element | Accepted |
| [0008](0008-management-through-the-cli.md) | Plugins and MCP servers are managed by running `claude`, not by editing its state | Accepted |
| [0009](0009-license.md) | Open-source license: Apache-2.0 | Accepted |
| [0010](0010-contribution-model.md) | Developer Certificate of Origin | Accepted |
| [0011](0011-install-channel-aware-updates.md) | Updates depend on the install channel | Accepted |
| [0012](0012-local-first-no-telemetry.md) | No network use without a choice, no telemetry | Accepted |
| [0013](0013-microsoft-store-as-msix.md) | The Microsoft Store package is an MSIX built outside Tauri's bundler | Accepted |
| [0014](0014-facts-not-wording.md) | The project ships facts about Claude Code, never Anthropic's wording | Accepted |
| [0015](0015-reference-download-with-curl.md) | Reference information is downloaded with the system's `curl`, when the user asks | Accepted |
| [0016](0016-one-file-per-platform.md) | One file per platform, 64-bit only, one removable data folder | Accepted |
| [0017](0017-one-theme.md) | The app ships one theme, in light and dark, and no theme editor | Accepted |

Smaller choices did not need a record of their own. The interface has a small hash router of its own instead of a routing library that had not reached 1.0. There is no price table: cost figures are the estimates Claude Code records, labelled as estimates. Profiles refuse anything that looks like a credential, because they are meant to be shared.
