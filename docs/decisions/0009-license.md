# 0009. Open-source license

Status: **accepted**. Date: 2026-11-17. The license is Apache-2.0.

This is engineering research, not legal advice.

## Context

The project is to be open source, so it needs a license: without one, code is not open source, however visible it is.

Facts that bear on the choice:

- The app is a desktop program distributed as binaries through installers and package managers. It is not a library.
- Its name refers to another company's trademark, so what the license says about trademarks matters.
- Dependencies (540 crates, about 250 npm packages) are MIT, Apache-2.0, BSD, ISC, Zlib, Unicode-3.0 and MPL-2.0; fonts are OFL-1.1. None is GPL, LGPL-only or AGPL. See [legal/third-party-audit.md](../legal/third-party-audit.md).
- The project's goals include openness, community maintenance and distribution through package repositories and possibly app stores.

## Options

| | MIT | Apache-2.0 | BSD-2-Clause / BSD-3-Clause | GPL-3.0-or-later |
|---|---|---|---|---|
| Kind | Permissive | Permissive | Permissive | Strong copyleft |
| Commercial use, modification, redistribution | Allowed | Allowed | Allowed | Allowed, under the same license |
| Closed-source forks | Allowed | Allowed | Allowed | Not allowed: a distributed fork must offer its source under GPL |
| Patent grant | None stated | Explicit grant from each contributor; ends for anyone who sues over the work | None stated | Explicit grant |
| Trademarks | Silent | States that no trademark rights are granted | BSD-3 forbids using contributors' names to endorse derivatives; BSD-2 is silent | Silent, with optional additional terms |
| Attribution duty when redistributing | Keep the copyright and license text | Keep the license, copyright notices and any `NOTICE` file; say which files were changed | Keep the copyright and license text | Keep notices; provide source |
| Length and familiarity | Very short, universally understood | Longer; well understood by companies | Short | Long; some companies avoid it |
| Works with current dependencies | Yes | Yes | Yes | Yes (all are GPL-3 compatible) |
| Code reuse by others | Into anything | Into anything except GPL-2.0-only projects | Into anything | Only into GPL-compatible projects |
| App stores | No issue | No issue | No issue | Apple's store terms have conflicted with GPL in the past; a risk if the Mac App Store is ever wanted |
| Contributor expectations | No friction | No friction | No friction | Some contributors prefer it, some employers forbid it |

Dual licensing as `MIT OR Apache-2.0` is the Rust library convention. It maximises reuse of individual crates but gives an end-user application little beyond what Apache-2.0 alone gives, and it means two license texts and two sets of obligations to explain.

## Recommendation

**Apache-2.0**, for three reasons specific to this project:

1. **Patents.** Contributors grant a patent licence for what they contribute. A community project that takes outside pull requests benefits from this being explicit. MIT and BSD leave it to implication.
2. **Trademarks.** Section 6 says the license grants no trademark rights. For a project whose own name and whose subject matter involve trademarks, having that stated in the license is useful.
3. **Notices.** The `NOTICE` mechanism gives a defined place for attribution that redistributors must carry forward, which suits an app repackaged by several package managers.

Its costs are a longer text and the duty for redistributors to state changes, both minor for an application.

**Choose MIT instead** if the maintainer values the shortest possible terms over the patent and trademark clauses. Everything else in the project works the same.

**Choose GPL-3.0-or-later instead** only if preventing closed-source forks is itself a goal. It narrows who can reuse the code and may complicate app-store distribution.

BSD offers nothing here that MIT or Apache-2.0 does not.

## Outcome

`LICENSE` holds the unmodified Apache-2.0 text as published at apache.org (SHA-256 `cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30`); `NOTICE` exists; the `license` fields in `Cargo.toml`, `package.json` and the Tauri bundle configuration say `Apache-2.0`.

The copyright line is in `NOTICE`.
