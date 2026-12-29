# Diagnostics

Status: describes the feature as built.

Code: `apps/desktop/src/features/diagnostics/DiagnosticsPage.svelte`; `crates/application/src/diagnostics.rs`, which calls the environment, settings, registry, document, MCP and plugin services.

## Purpose

Run one pass over what the other features already know and turn it into findings a person can act on. Each finding says what is wrong, why it matters and which page fixes it. Diagnostics changes nothing.

## User stories

- As a beginner I can see in one place whether my setup has a problem, most serious first.
- As a user I can go from a finding straight to the page, and the setting or file, that fixes it.
- As a user I can copy the report as text to ask for help, without a credential in it.
- As a user I can see which checks ran, including the ones that found nothing.

## Functional requirements

1. `diagnostics_run` takes an environment and an optional project root and returns the time of the run, the findings, and the names of the checks that ran.
2. Findings are sorted by severity (danger, warning, info), then by area.
3. A finding has a stable id, severity, area, title, detail, an optional route and an optional label for the route's button.
4. The checks and their findings:

   | Area | Finding id | Severity | Raised when |
   |---|---|---|---|
   | Installation | `install.missing` | Warning | No executable was found |
   | Installation | `install.unreadable` | Warning | An executable did not report a version |
   | Installation | `install.multiple` | Warning, or info when all are one version | More than one installation works |
   | Installation | `install.not-on-path` | Warning | The active installation is not on `PATH` |
   | Installation | `wsl.version-1` | Warning | The environment is a WSL 1 distribution |
   | Settings | `settings.invalid-json` | Danger | A settings file does not parse |
   | Settings | `settings.not-strict-json` | Warning | A settings file has comments or trailing commas |
   | Settings | `settings.ignored-here` | Warning | A value is set in a file Claude Code ignores it from |
   | Settings | `settings.removed`, `settings.deprecated` | Warning | A key in use is marked deprecated in the registry, or was removed or stopped having any effect in the installed version or an earlier one |
   | Settings | `settings.unrecognised` | Info | A top-level key in a file is described by no source |
   | Settings | `settings.cleanup-zero` | Danger | `cleanupPeriodDays` is 0 in effect |
   | Permissions | `sandbox.unsupported-on-windows` | Warning | The sandbox is on in effect and the environment is Windows |
   | Permissions | `sandbox.programs-missing` | Warning | The sandbox is on in effect on Linux or WSL and bubblewrap or socat is not found. Looked for, never run |
   | Permissions | `sandbox.needs-wsl-2` | Warning | The sandbox is on in effect in a WSL 1 distribution |
   | Permissions | `permissions.bypass-mode` | Danger | The default mode in effect is `bypassPermissions` |
   | Permissions | `permissions.skip-bypass-prompt` | Warning | `skipDangerousModePermissionPrompt` is on |
   | Permissions | `permissions.invalid-rule`, `permissions.broad-allow`, `permissions.rule-pitfall` | Warning, warning, info | A rule in effect is malformed, is a risky allow rule, or has a known pitfall |
   | Hooks | `hooks.unknown-event` | Warning | A hook event in effect is not in the registry |
   | Hooks | `hooks.destructive-command` | Warning | A hook command in effect matches a destructive pattern |
   | Status line | `statusline.destructive-command` | Warning | The status line command in effect matches a destructive pattern |
   | Skills and agents | `documents.invalid` | Warning | A document has an error-level problem |
   | Instructions | `instructions.missing-import` | Warning | An instruction file imports a file that does not exist |
   | Instructions | `instructions.large` | Info | An instruction file is estimated above 8,000 tokens |
   | MCP servers | `mcp.invalid-json` | Danger | The project's `.mcp.json` does not parse |
   | MCP servers | `mcp.server-problem`, `mcp.pending-approval` | Warning, info | A server entry has a problem, or a project server awaits approval |
   | MCP servers | `mcp.unfinished-change` | Warning | A change to a server was cut off or could not be put back, and its entry is still kept in the app's data folder |
   | Plugins | `plugins.enabled-not-installed`, `plugins.files-missing` | Warning | A plugin is switched on but not installed, or its folder is gone |

   Further checks:

   | Area | Finding id | Severity | Raised when |
   |---|---|---|---|
   | Installation | `install.version-not-allowed` | Warning | The installed version is outside `requiredMinimumVersion` or `requiredMaximumVersion` |
   | Settings | `settings.bad-value`, `settings.unlisted-value` | Warning, info | A value in any settings file has the wrong type or range, or is not in its list of choices (the rules a save is held to) |
   | Settings | `env.outdated` | Warning | A variable in an `env` setting is deprecated, or was removed in the installed version or an earlier one |
   | Settings | `env.shared-credential` | Warning | The project's shared settings hold a credential in `env` |
   | Settings | `settings.read-only` | Info | A user, project or local file cannot be written |
   | Missing programs | `programs.missing` | Warning | A hook, the status line or a local MCP server names a program that is not there. Only folders are looked into; nothing runs. No finding when it cannot be told: a shell builtin, a variable, a relative path, a tool Git Bash brings, or an unknown `PATH`. A folder of the `PATH` on another computer is not looked at: the later folders still are, and a program found in none of them is then not reported missing |
   | Missing programs | `programs.git-missing` | Info | Git is not on the `PATH` |
   | Skills and agents | `skills.broken-link`, `skills.unknown-reference` | Warning | A skill links to a file that is not there, or an agent asks for a skill that is not there |
   | Hooks | `hooks.malformed` | Warning | An entry Claude Code cannot use |
   | This app | `app.database` | Danger | The app's database cannot be used |
   | Any | `diagnostics.check-failed` | Warning | A group of checks could not run; its checks are then not listed as run |

5. Routes are page paths with a query, for example `settings?scope=user&key=<key>`, `settings?scope=<level>&view=raw`, `permissions`, `hooks`, `statusline`, `skills?file=<path>`, `agents?file=<path>`, `instructions?file=<path>`, `mcp`, `plugins`, `environments`.
6. With nothing to attend to, the page shows a verdict first: everything looks right, or "Nothing is wrong" when there are only notes, marked "All good". With findings that need attention their groups are the verdict. The findings are grouped as "Fix these", "Needs a look" and "Good to know" (notes, with a neutral dot), each a row with a dot, one short line and a button to its route. A title says the thing in plain words, with a technical name such as a permission rule in the line below, and a button that only leads to a page names the page. The row "What was checked" says how many checks ran and when, and opens the list of them. When MCP servers are configured, a row leads to them with "Check connections", without raising a finding: "MCP servers have not been checked yet", or, after a check since the app started, when that was.
7. "Check again" runs the checks again. "Copy report" copies the findings as plain text: severity, area, title, detail.
8. The page re-runs when the environment or project changes, and when the window regains focus after 30 seconds.

## Non-functional requirements

- Every check reads local state. There is no network access and nothing is written.
- The installation check uses the environment status the app already holds for this session, and probes only when none is held yet. A visit to the page or "Check again" does not force a new probe, so it does not start a stopped WSL distribution that has already been checked. The first check of an environment in a session does probe it: it finds the executables, runs each with `--version`, and for WSL runs the probe inside the distribution. A fresh check is made from the Environments page.
- Titles and details pass through redaction in one place, so every finding is masked the same way.
- The registry is read from its snapshot; a snapshot is built first if none exists for the installed version.

## Inputs and outputs

| Input | Output |
|---|---|
| Environment, optional project root | `DiagnosticsReport` |

## Data contracts

| Command | Arguments | Result |
|---|---|---|
| `diagnostics_run` | `SettingsQuery` | `DiagnosticsReport` (`ranAt`, `Finding[]`, `checks`) with `Severity` |

## Dependencies

Environments, Settings, the capability registry, Documents, MCP servers, Plugins, and the rule and hook analysis in `domain/src/permissions.rs` and `security.rs`. Projects, for a project root.

## Edge cases

- The list of checks names only those that ran.
- Programs are looked up on the `PATH` of the user's shell. On macOS and Linux it is unknown when the login shell could not be asked, and then nothing is reported missing.
- Without a project, project-level files are not looked at.
- The same finding id can occur several times, once per rule, file or server.
- A route is built in one place (`route_to`), which encodes every value, so a file or setting name may hold any character.
- The destructive-hook finding covers only handlers whose text matches a destructive pattern; a hook that only reaches the network is not reported here.

## Error handling

| Situation | Behaviour |
|---|---|
| Environment cannot be reached, or settings or registry cannot be read | The whole run fails with that error; the page shows it with a retry |
| A group of checks fails | A `diagnostics.check-failed` warning; its checks are not listed as run |
| Unregistered project root | `INVALID_INPUT` from the settings step |

## Security implications

- The report is meant to be copied into a bug report. Redaction masks anything in a title or detail that looks like a credential, including inside a rule or a hook command.
- File paths appear in findings. They are not masked.
- Diagnostics starts no Claude Code session and connects to no MCP server. It runs `claude --version` only when the environment has not been checked yet in this session, and `claude --help` only when a registry snapshot has to be built.

## Acceptance criteria

1. A healthy setup has no findings, and at least twelve checks are listed.
2. A setup with known problems raises the expected finding ids for settings, permissions, hooks, MCP, documents, instructions and plugins.
3. Findings are ordered most serious first, and every finding has a route and a detail.
4. The Windows sandbox finding is raised only for a Windows environment with the sandbox on in effect.
5. A destructive hook command is reported once, as a warning, naming the event and the command, and an ordinary command is not.
6. A token in a title or detail is masked.
7. In the page, findings are explained and a finding's button leads to another page.
8. Installation findings are raised for a missing, broken, duplicate or off-`PATH` installation and for WSL 1.
9. The remaining finding ids in requirement 4 are raised under their conditions.
10. "Copy report" produces the text in requirement 7.

## Testing

| Criterion | Covered by |
|---|---|
| 1, 2, 3 | `feature_tests::diagnostics_find_real_problems_and_stay_quiet_otherwise` |
| 4 | `tests_diagnostics::the_sandbox_is_questioned_only_on_windows`; journey "the sandbox is said not to work on Windows" (`windows.spec.ts`) |
| Further checks | `tests_diagnostics.rs` (one raising and one quiet case each), `diagnostics/programs.rs` and `checks.rs` tests; journey in `settings-diagnostics.spec.ts` |
| 5 | `feature_tests::destructive_hook_commands_are_flagged_wherever_they_already_exist` |
| 6 | `application/src/diagnostics.rs::findings_never_carry_a_token` |
| 7 | Journey "diagnose: findings are explained and lead to the page that fixes them" |
| 8 | `tests_diagnostics::a_missing_broken_doubled_or_unlisted_installation_is_reported`, `a_wsl_1_distribution_is_reported_and_wsl_2_is_not` |
| 9 | `tests_diagnostics.rs` (comments in a settings file, a removed setting, the skipped bypass warning, a large instruction file, an unreadable `.mcp.json`, lost plugin files) |
| 10 | Journey "Copy report puts every finding on the clipboard, without credentials" |

A route's values arriving unchanged is tested by `tests_diagnostics::a_link_to_a_file_or_a_setting_carries_any_name` and, through to the document that opens, by the journey "a link from Diagnostics opens the right file" (`documents.spec.ts`). Nothing tests the behaviour when a later group of checks fails.

## Not built

- Fixing a finding from this page. Each finding links to the page that does.
- Hiding or acknowledging a finding.
- A saved history of reports, or export to a file. The report is copied as text.
- Checks that need the network or a running process: connection tests for MCP servers, authentication, update availability.
- A check of the app's data folder.
