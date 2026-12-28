# 0014. The project ships facts about Claude Code, never Anthropic's wording

Status: accepted. Date: 2026-11-18.

## Context

To know what Claude Code can do, the project reads four of Anthropic's reference pages and captures the `--help` output of every command. The pages and the help output are Anthropic's and carry no open license, so they cannot be redistributed under Apache-2.0.

## Decision

1. **The material stays outside the repository.** The pages and the real help captures live in a `reference` folder beside the repository, or wherever `CCT_REFERENCE_DIR` points. They are never committed.
2. **What is derived from them is facts.** `cargo run -p cct-application --bin reference-data -- documented` reads the pages and writes `crates/application/data/documented-capabilities.json`: registry entries holding names, value types, accepted values, defaults, ranges, scopes, versions and links, with every description removed. A setting that is new to the data needs a title and a sentence of the project's own in `crates/application/data/setting-texts.json`, and a test fails until it has them. `... -- help` turns each help capture into a file that keeps its commands, options, value shapes, choices and defaults and replaces every description with a stand-in.
3. **Descriptions in the app come from sources that may be shown.** In order: the installed program's own help, read on the user's machine at run time; the JSON Schema Store settings schema, which is Apache-2.0 and attributed; and, for a handful of important entries nothing else covers, a sentence written for this project (`registry/overlay.rs`). A setting that still has none says that Anthropic's documentation explains it and links there.
4. **Test fixtures for the page parsers are written for the project.** They follow the layout of the real pages and name real settings; every sentence is the project's own.
5. **Tests that need the real material skip themselves where it is absent.** Where it is present they prove that the structure-only help files parse to exactly the same commands, options and value shapes as the real captures, and that the real pages still parse in full.
6. **`node scripts/check-no-reference-text.mjs` is run before publishing.** It looks for any run of seven ordinary words from the reference material in the tracked files.

## Alternatives

- **Ask Anthropic for permission.** Still possible, and would allow fuller descriptions. It is the maintainer's to pursue and nothing here prevents it.
- **Fetch the pages at run time with the user's consent.** Shows full descriptions without redistributing anything. It needs the network feature [decision 0012](0012-local-first-no-telemetry.md) reserves for later, and can be added on top of this.
- **Keep the text and rely on fair use.** A legal judgement the project should not need to make.

## Consequences

- Flags are fully described whenever Claude Code is installed. Every setting shown in basic mode and every hook event has a description. Dozens of advanced settings and most of the several hundred environment variables show a name, a type and a link instead.
- The sample-data mode shows stand-in descriptions for most flags, since it has no installed program to ask.
- Rebuilding the shipped data needs the reference folder, so it is a maintainer's task, not something CI can do.
- The parser does not treat a sentence after `default:` as a default value.
