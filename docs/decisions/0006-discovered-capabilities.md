# 0006. Settings and flags are discovered, never listed by hand

Status: accepted. Date: 2026-11-17.

## Context

Claude Code gains and loses settings and flags between releases, several times a month. An app with a built-in list is out of date on the day it ships and misleads users about what their installed version supports.

## Decision

1. A **registry** of capability entries (commands, options, settings, environment variables, hook events) is built per environment and CLI version by merging **providers**:
   - the installed CLI's `--help`, crawled recursively;
   - Anthropic's reference pages, parsed into a catalog;
   - the SchemaStore settings schema;
   - keys actually present in the user's files.
2. Each entry records which sources reported it, when, and with what confidence. Sources are merged by priority; a lower-priority source can add detail but cannot overrule what the installed CLI says exists.
3. The frontend renders controls from entry metadata. A value type it does not know gets the JSON editor. A key no source knows is still shown, labelled as unrecognised, and is never dropped.
4. A small hand-written **overlay** adds presentation hints only: which settings count as essentials, which are security-sensitive. It cannot create an entry.
5. Snapshots are stored per version and compared, producing notices of added, removed and changed capabilities after a CLI update.
6. The crawl runs `--help` only for subcommands listed under a standard "Commands" heading. Names found elsewhere in help text are recorded but never executed.

## Alternatives

- **A curated list.** Accurate descriptions, wrong the moment the CLI updates.
- **Help output only.** Always current, but help omits many settings and all environment variables.

## Consequences

- A new flag appears in the app when the user updates Claude Code, with no app release.
- What the reference pages establish is bundled at build time as facts only and can lag. Descriptions come from the installed CLI and the settings schema ([decision 0014](0014-facts-not-wording.md)).
- Help parsing must tolerate format changes; fixtures from real versions guard it.
