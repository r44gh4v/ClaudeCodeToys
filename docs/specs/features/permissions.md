# Permissions

Status: describes the feature as built on 2026-12-28.

Code: `apps/desktop/src/features/permissions/` (`PermissionsPage.svelte`, `ChangeRuleDialog.svelte`, `rules.ts`), `components/settings/SettingRow.svelte`, `components/LevelSentence.svelte`; `permissions_explain` and `sandbox_check` in `crates/application/src/api.rs`, `diagnostics/sandbox.rs`; `crates/domain/src/permissions.rs`, `security.rs`, `protection.rs`.

## Purpose

Show the permission rules in a settings file in plain language, let the user add, change and remove them, make sure a change that loosens protection is seen and confirmed first, and say when a sandbox that is turned on cannot run.

## User stories

- As a beginner I can read what a rule such as `Bash(npm run *)` means before I add it.
- As a careful user I can block a file or command and have that take effect without ceremony.
- As a user I am stopped and shown the consequence before a broad allow rule, or one that also opens the sandbox, is saved.
- As a user I can see, in one combined list, which file each rule comes from.
- As a user I can correct a rule, or move it to another list, without typing it again.
- As a user on Linux or WSL I am told when the sandbox I turned on is not working.

## Functional requirements

1. The level sentence offers the user, project, local and managed settings and the combined result ("what applies now"), kept in the address (`?scope=`). The project and local choices need a chosen project.
2. Rules are read from `permissions.deny`, `permissions.ask` and `permissions.allow` of the chosen file and shown in that order as "Blocked", "Always ask" and "Allowed without asking", each with a count. The page runs: "How sessions start", "Add a rule", the three lists, "Sandbox".
3. In effect lists the rules of every existing, valid file once per list, with a chip for each level that holds the rule.
4. Every shown rule is sent to `permissions_explain`. A row is titled with the report's `title`, a few words such as "Reading ./.env" (`rule_title` in `permissions.rs`, tested for every tool), with the rule below it. It shows any notes, "Not valid" when Claude Code would skip the rule, "Very broad" for a risky allow rule, and for an exception the whole sentence, because its title and list alone would mislead. A hidden rule is titled "Hidden rule".
5. Adding a rule: choose Allow, Ask or Block, type the rule. The draft is explained 200 ms after typing stops, under the box. The review of an allow rule that loosens protection asks "Allow this without asking?" and its button is "Allow without asking". The same question is asked when a rule is moved to the allow list. A change that lifts a block asks "Stop blocking this?" (or "Change what is blocked?" when only the text of a block changes), and one that drops an ask asks "Stop asking first?" (or "Change when Claude asks?"). The Add button is off while the draft is empty, invalid, or a change is in progress. Adding is one `arrayAdd` edit on `permissions.<list>`.
6. In the view of one level every entry has its own row, also a text written twice. Removing is chosen from the "..." menu of a row: one `arrayRemove` edit, or, where the same text stands more than once, a `remove` of that place alone. The focus then goes to the menu of the row that took its place.
7. The menu of a row, in the view of one level only, also moves the rule to either other list (the same change as in the dialog; an entry is unavailable when that list holds the text already). "Change" opens a dialog with the rule and its list. In the same list the entry is replaced where it stands (`set` with its index), so the file's layout and the rule's place are kept. Another list is one change: `remove` of the place and `arrayAdd` to the other list. A text that the target list already holds is said to be there and cannot be saved. A rule that holds a credential and has not been shown is not filled in: an empty box keeps it, and a masked text is never written. If the file changed since the dialog was opened, the dialog says so and saves nothing; a save that races with an outside change is refused as a conflict.
8. "How sessions start" shows the registry's `permissions.*` settings other than the three lists, the starting mode first, each as the row the Claude settings page has: its name, one line and the value in words. The key, the default, where it is set, the longer explanation, the documentation and removing the value are in the details the row opens. A value that cannot be changed here is text, not a control. A value that this level does not set shows the one in effect, with where it comes from beside the title. Advanced ones appear only when set in this file or when the advanced switch is on. "Sandbox" shows `sandbox.enabled` and every `sandbox.*` setting that is set in this file or in effect; the rest need the advanced switch.
9. When the environment's operating system is Windows, the Sandbox section says the sandbox has no effect there. On Linux and WSL, when the sandbox is on in effect, the section says so if it cannot run: bubblewrap or socat is not found, or the distribution runs on WSL 1. It names what is missing, how to install it, and whether commands then run without the sandbox or Claude Code refuses to start (`sandbox.failIfUnavailable`). The programs are looked for on the `PATH` (or at the path the organisation's settings give), never run; when that cannot be done, the section says the check was not made. Diagnostics reports the same.
10. Managed and In effect are read-only. A file that is not valid JSON says nothing about its rules or values: the page names it, shows nothing for its level, and has "Fix it as text", which opens it on the Claude settings page. In effect still lists the rules of the other files, and an empty list there says "None in the files that can be read."

### What the analysis says about a rule

A rule is a tool name, optionally followed by a specifier in parentheses. The analysis is in `domain/src/permissions.rs` and does not evaluate rules the way Claude Code does at run time. Which rules Claude Code leaves out was observed from the program, which the [trials with the real Claude Code](../../testing/claude-code.md) ask again.

A rule that matches a deny rule is refused, whatever else matches it; otherwise one that matches an ask rule is asked about, whatever allow rules match it. Where a rule stands in its list matters in one case only. In a deny or ask list, a `Read` or `Edit` rule whose path starts with `!` is an exception: files it matches are taken out of the rules above it, in the same list of the same file, that have a plain or `./` path. The public documentation does not say whether an exception for `Read` also reaches `Edit` rules, or the other way round: such a change is confirmed, and worded as a possibility. An exception does nothing as the first rule, does not reach rules whose path starts with `/`, `~/` or `//` (also when one of these follows the `!`), does not change the rules of another file, and cannot reopen a folder that is covered as a whole. In an allow list and on other tools the app claims nothing about a `!`.

| Result | Meaning |
|---|---|
| `valid` false | Claude Code skips it or it matches nothing: empty, unbalanced parentheses or anything after them, no tool name, a tool name that starts with a small letter or has other characters, empty parentheses, `*` in the tool name of an allow rule (except after one MCP server), parentheses after an MCP name (ask and deny rules about one tool take `parameter:value`), `:*` on a file tool, wildcards in a web search rule, or a web fetch rule without `domain:` |
| A rule needs a newer version | An ask or deny rule about a parameter of an MCP tool is read from 2.1.352 on. The analysis carries a note saying so, the change review mentions it, and Diagnostics reports the rule as skipped when the installed version is older |
| `breadth` | `exact`, `pattern` (has a wildcard), `wholeTool`, `everything` |
| `covers` | What the rule applies to, in words, per tool (shell commands, reading, editing, web fetches by domain, skills, subagents, MCP servers and tools) |
| `notes` | Pitfalls: path rules on `Write`, `Glob`, `Grep` or `NotebookEdit` that never match; a shell wildcard with no space before it; shell deny rules matching text only; an exception whose path starts with `/`, `~/` or `//` |
| `riskyToAllow` | Every tool; a whole shell, `Edit`, `Write`, `WebFetch`, subagent or MCP tool; or a shell rule that starts with a command from a fixed list (for example `rm`, `sudo`, `curl`, `git push`) |

### What needs confirmation

Decided by `assess_settings_change` on one file before and after, told whether it is your own file or one of a project's, so the same rules hold for this page, the Settings form, the JSON view, profiles and History. A change to the starting mode or to a sandbox or permission setting that lets more happen is confirmed, and so is an allow rule that is very broad or also opens the sandbox. Other allow rules are saved at once. A change that only holds more back never asks. Values named in a message are masked. The preview says whether a change lets more happen (`loosensProtection`), by a setting or by a skill, command or agent: the review is then titled as a question, which the caller may word, and otherwise "Review before saving". A high-risk change also needs a box ticked.

Rules:

| Change | Warning | Confirmation |
|---|---|---|
| Allow rule added, risky | Danger: `permissions.broad-allow` | Yes, with a tick box |
| Rule added to any list, not valid | Warning: `permissions.invalid-rule` | No |
| Deny or ask rule added that only newer versions read | Info: `permissions.rule-needs-version` | No |
| Allow rule added that also opens the sandbox, since Claude Code adds these to the sandbox's lists: `WebFetch(domain:...)`, or `Edit(...)` with a path that leaves the project (`//`, `~/`, a `..` step, and in your own settings a single `/`) | Warning: `permissions.sandbox-opened` | Yes |
| Allow rule added, otherwise | Info: `permissions.allow-added` | No; saved at once |
| Deny rule removed, also when it becomes an ask or allow rule | Warning: `permissions.protection-removed` | Yes |
| Ask rule removed, also when it becomes an allow rule | Warning: `permissions.protection-removed` | Yes |
| Ask rule that is a deny rule afterwards, with no exception taking from it | None | No: stricter |
| Exception (`!`) in a deny or ask list that reaches a rule it did not reach before: added, moved below the rule, or the copy of the rule after it removed | Warning: `permissions.exception-added` | Yes |
| Exception removed, or added where it reaches no rule that was there before | None | No |
| Deny or ask rule added that Claude Code reads, allow rule removed | None | No; saved at once with Undo |

The starting mode, `permissions.defaultMode`. In a project's two files Claude Code ignores `auto` and `bypassPermissions`, so there they count as not set before a change, and removing one asks nothing. With none set, Claude Code chooses one, and which one differs between versions and ways of starting it (it can be auto mode). So "not set" is read as the manual mode before a change and as auto mode after it, unless `disableAutoMode` is set.

| Change | Confirmation |
|---|---|
| To `bypassPermissions` | Yes, with a tick box |
| To `auto` from anything but `bypassPermissions` | Yes |
| To `acceptEdits` from `default`, `manual`, `plan`, `dontAsk` or not set | Yes |
| Removed, when it was `default`, `manual`, `plan`, `dontAsk` or `acceptEdits` | Yes |
| To `default`, `manual`, `plan` or `dontAsk`; from a freer mode to a less free one | No. Leaving `dontAsk` turns refusals into questions; nothing runs without a yes |

Every other permission and sandbox setting of the settings reference (`protection.rs`):

| Setting | Asks when |
|---|---|
| `skipDangerousModePermissionPrompt` | Turned on (tick box) |
| `permissions.disableBypassPermissionsMode` | `disable` is removed |
| `disableAutoMode`, `permissions.disableAutoMode` | `disable` is removed from both places |
| `useAutoModeDuringPlan` | In effect again after it was `false` |
| `permissions.denyInsteadOfPrompting` | Never: turning it off only brings questions back |
| `permissions.additionalDirectories` | A folder is added |
| `permissions.blockReadsOutsideWorkingDirectories`, `permissions.blockWritesOutsideWorkingDirectories` | It goes from `true` to anything else |
| `allowManagedPermissionRulesOnly` | It goes from `true` to anything else |
| `autoMode.allow`, `autoMode.environment` | An entry is added |
| `autoMode.soft_deny`, `autoMode.hard_deny` | An entry is removed, or the built-in rules (`$defaults`) are left out |
| `autoMode.classifyAllShell` | It goes from `true` to anything else |
| `sandbox.enabled`, `sandbox.failIfUnavailable` | It goes from `true` to anything else. In a project or local file, also when `false` is written where the key was not set: it counts over your own `true` |
| `sandbox.autoAllowBashIfSandboxed` | Turned on, or a `false` is removed while the file does not turn the sandbox off (before Claude Code 2.1.324 it was on unless set) |
| `sandbox.excludedCommands` | A command is added |
| `sandbox.allowUnsandboxedCommands` | In effect again after it was `false` |
| `sandbox.filesystem.allowWrite`, `allowRead` | A path is added |
| `sandbox.filesystem.denyRead`, `denyWrite` | A path is removed |
| `sandbox.filesystem.disabled` | Turned on |
| `sandbox.filesystem.ask` | A path is removed, asked about for writing only, or its approval can now be kept beyond the session |
| `sandbox.filesystem.allowManagedReadPathsOnly` | It goes from `true` to anything else |
| `sandbox.ignoreViolations` | Never: it silences reports, the sandbox blocks as before |
| `sandbox.enableWeakerNestedSandbox`, `enableWeakerNetworkIsolation`, `allowNewRepositories` | Turned on |
| `sandbox.allowAppleEvents`, `allowNestedUserNamespaces` | Turned on (tick box) |
| `sandbox.ripgrep`, `bwrapPath`, `socatPath` | Set or changed. Removing it goes back to the usual program and does not ask |
| `sandbox.network.allowedDomains`, `allowUnixSockets`, `allowMachLookup` | An entry is added |
| `sandbox.network.deniedDomains` | A domain is removed |
| `sandbox.network.strictAllowlist`, `allowManagedDomainsOnly` | It goes from `true` to anything else |
| `sandbox.network.allowLocalBinding`, `allowAllUnixSockets` | Turned on |
| `sandbox.network.httpProxyPort`, `socksProxyPort`, `tlsTerminate` | Set or changed. Removing it goes back to the built-in behaviour and does not ask |
| `sandbox.credentials.files`, `envVars` | A protected entry is removed, a `deny` becomes a `mask`, or a `mask` lets more through (more hosts, fewer masked claims, a weaker fallback, another pattern) |
| `sandbox.credentials.preset` | Set to `none` |
| `sandbox.credentials.allowPlaintextInject` | Turned on |
| `sandbox.credentials.awsPairs` | A pair is added |
| `sandbox.credentials.sigv4.streaming`, `presigned`, `sigv4a` | Set to `passthrough` |

Not asked about: `skipAutoPermissionPrompt`. It does nothing from Claude Code 2.1.353 on, and before that it only hid a one-time notice.

Not judged: what another settings file says. The comparison is of the one file being changed.

What a change brings in from outside is asked about too (`outside.rs`), in every file. A variable, a marketplace or a plugin that is taken away or switched off asks nothing.

| Setting | Asks when |
|---|---|
| `env`, a variable that moves traffic: a name ending `_BASE_URL`, `_PROXY` or `_ENDPOINT`, `OTEL_EXPORTER_...`, the switches to another provider and the like | Set or changed (a switch: turned on) |
| `env`, the `OTEL_LOG_...` switches that add what was typed or read to monitoring data | Turned on |
| `env`, a credential: a name that reads like one, or one of the variables that pick an account or a client certificate | Set or changed; the value is masked |
| `env`, a variable that decides what runs: `PATH`, `NODE_OPTIONS`, `LD_...`, `DYLD_...`, shell start-up files, git's commands, the editor, pager and password programs (`EDITOR`, `PAGER`, `GIT_ASKPASS` and the like), the package managers' settings, the folders Claude Code loads plugins and its configuration from | Set or changed. A variable that names a command is asked about as that command |
| `env`, trusted certificates such as `NODE_EXTRA_CA_CERTS` | Set or changed |
| `env`, `NODE_TLS_REJECT_UNAUTHORIZED` set to `0`, or `GIT_SSL_NO_VERIFY` turned on | Set (tick box) |
| `env`, switches that take a check away, such as `CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS` | Turned on (tick box) |
| `extraKnownMarketplaces`, `additionalMarketplaces` | A marketplace is added, or comes from somewhere else |
| `enabledPlugins` | A plugin is switched on |
| `enableAllProjectMcpServers` | Turned on |
| `enabledMcpjsonServers` | A server is added |

An empty value unsets a variable and asks nothing. A test in the application crate holds the list of documented variables that are caught, so a new one in the reference data has to be looked at.

Approving a project's server is asked about once: where turning it back on in another settings file was just confirmed, the approval is not asked about again.

## Non-functional requirements

- Explanations are computed by the backend and cached by the page for as long as the rule text is the same.
- At most 500 rules are explained per request.
- Text is plain language; a rule is always shown exactly as written.

## Inputs and outputs

| Input | Output |
|---|---|
| Environment, optional project, level | Rules per list with explanation, notes and flags |
| A rule and a list | The settings file with the rule added, changed, moved or removed, a history entry |

## Data contracts

| Command | Arguments | Result |
|---|---|---|
| `settings_overview` | `SettingsQuery` | `SettingsOverview` |
| `registry_get` | `RegistryQuery` with kind `setting` | `RegistryView` |
| `permissions_explain` | `ExplainRulesArgs` (`RuleQuery[]` with `RuleList`) | `RuleReport[]` (`RuleAnalysis` with `RuleBreadth`, `explanation`) |
| `config_preview`, `config_commit` | `ChangeRequest` with `JsonEdit` `arrayAdd`, `arrayRemove`, `set`, `remove` | `ChangePreview`, `CommitResult` |
| `sandbox_check` | `SettingsQuery` | `Finding[]` (empty when nothing stands in the way, or the sandbox is off) |

## Dependencies

Settings (layers and rows), Projects, the capability registry, the change flow, History.

## Edge cases

- Adding a rule that is already in the list changes nothing and writes nothing.
- A change queued behind a removal in the same list is not moved on to the new content, since places have shifted; the backend refuses it as a conflict.
- A `true` for `sandbox.allowUnsandboxedCommands` written to a project's file where it was not set is not asked about: Claude Code 2.1.285 and later keep your own `false` over it, older versions do not.
- New text for a deny or ask rule lifts the old one, so it is confirmed even when the new rule covers more.
- Programs that are found may still fail to start (Ubuntu can restrict bubblewrap with AppArmor); the check does not claim the sandbox works.
- The same rule text in two lists is two rows.
- In In effect, rules from a file whose `permissions.defaultMode` is ignored are still listed: only that key is ignored.
- A rule beyond the 500th has no explanation.
- A registry without sandbox settings shows "No sandbox settings found".

## Error handling

The change flow's errors apply: conflict on disk, malformed file, read-only file, confirmation required. A cancelled review leaves the file and the draft as they were. Settings or registry load failures show an error state with retry.

## Security implications

- The backend, not the page, decides what weakens protection and refuses the commit without `confirmed`.
- The danger tick box must be ticked before the save button is enabled.
- The explanation is advice. It does not prove what Claude Code will match.
- The fixed list of risky commands is a heuristic: a harmful command that is not on it is not flagged.

## Acceptance criteria

1. Rules parse into tool and specifier; parentheses inside the specifier are literal; malformed rules are reported as not valid.
2. Breadth is classified as exact, pattern, whole tool or everything, including MCP forms.
3. The risky allow rules in the test list are flagged and the safe ones are not.
4. Known pitfalls produce their notes.
5. Explanations read as full sentences for allow, ask and deny.
6. `permissions_explain` returns one report per rule, in order.
7. Adding a broad allow rule opens the review, keeps Save off until the box is ticked, and Cancel leaves the file unchanged.
8. Adding a deny rule saves at once and keeps the rules already there.
9. Removing a deny or ask rule needs confirmation; the backend refuses it otherwise.
10. Removing a rule from the page removes only that rule.
11. In effect shows each rule once with the levels it comes from.
12. The Windows sandbox notice appears only for a Windows environment.
13. Every permission and sandbox setting that loosens is confirmed, and the way back is not. So is an allow rule that also opens the sandbox.
14. An exception rule is explained as one, and adding one that reaches a rule is confirmed while removing it is not.
15. A rule can be changed in place or moved to another list, keeping the file's layout, without ever writing a masked text, and nothing is written when the file changed meanwhile.
16. A sandbox that is on without its programs is reported on Linux and WSL, on the page and in Diagnostics, and a check that could not be made says so.

## Testing

| Criterion | Covered by |
|---|---|
| 1 | `domain/src/permissions.rs::parses_rules` |
| 2 | `classifies_breadth` |
| 3 | `flags_risky_allow_rules` |
| 4 | `notes_known_pitfalls` |
| 5 | `explains_in_plain_language` |
| 6 | `feature_tests::rules_are_explained` |
| 7 | Journey "a change that weakens protection is shown first and can be refused"; `security.rs::allow_rules_are_graded`; `pipeline_tests::loosening_security_needs_confirmation` |
| 8 | Journey "lock down permissions: a blocking rule is added without ceremony" |
| 9 | `security.rs::removing_protection_needs_confirmation` |
| 10 | Journey "a rule is removed on its own, and the combined view names where each comes from"; `jsondoc.rs::array_add_is_idempotent_and_remove_works` |
| 11 | The same journey |
| 12 | Journey "the sandbox is said not to work on Windows" (`windows.spec.ts`) |
| 13 | `domain/src/protection.rs` and `domain/src/outside.rs` tests, one group per kind of setting; `tests_secrets::the_documented_variables_that_are_asked_about`; `security.rs::a_rule_may_become_stricter_without_a_question_and_no_other_way`, `a_starting_mode_is_asked_about_when_it_can_let_more_happen`, `a_mode_a_project_file_cannot_set_was_not_set_there`, `an_allow_rule_that_also_opens_the_sandbox_is_asked_about`; `pipeline_tests::what_a_value_means_depends_on_whose_settings_file_it_is_written_to` |
| 14 | `permissions.rs::a_rule_that_starts_with_an_exclamation_mark_is_an_exception_not_a_block`; `security.rs::an_exception_is_asked_about_when_it_is_added_and_not_when_it_goes`, `the_place_of_an_exception_decides_what_it_reaches`, `an_exception_of_one_tool_only_may_reach_the_rules_of_the_other` |
| 15 | Journeys "a rule is changed where it stands, or moved to another list with the change shown first", "an exception rule is explained, keeps its place, and a rule written twice is removed once", "a rule that holds a credential is moved without ever being filled in masked"; `jsondoc.rs::replacing_a_list_entry_changes_only_that_entry`; `changes.test.ts` |
| 16 | `tests_diagnostics` (the sandbox tests); journey "a sandbox that is on without its programs is said not to run, on the page and in Diagnostics" |

The add-rule review dialog and the change-rule dialog are in the dialog accessibility audit (`accessibility-dialogs.spec.ts`).

## Not built

- Testing a rule against a sample command or path. The app would have to match rules exactly as Claude Code does, and a result that disagreed with it would be a false promise.
- Reordering controls. Deny wins over ask and ask over allow wherever a rule stands; only a `!` rule depends on its place, and changing a rule keeps its place.
