# Permissions

Status: describes the feature as built on 2026-11-23.

Code: `apps/desktop/src/features/permissions/PermissionsPage.svelte`, `components/ScopePicker.svelte`, `components/settings/SettingRow.svelte`; `permissions_explain` in `crates/application/src/api.rs`; `crates/domain/src/permissions.rs`, `security.rs`.

## Purpose

Show the permission rules in a settings file in plain language, let the user add and remove them, and make sure a change that lets Claude do more without asking is seen and confirmed first.

## User stories

- As a beginner I can read what a rule such as `Bash(npm run *)` means before I add it.
- As a careful user I can block a file or command and have that take effect without ceremony.
- As a user I am stopped and shown the consequence before a broad allow rule is saved.
- As a user I can see, in one combined list, which file each rule comes from.

## Functional requirements

1. A level picker offers User, Project, Local, Managed and In effect, kept in the address (`?scope=`). Project and Local need a chosen project.
2. Rules are read from `permissions.deny`, `permissions.ask` and `permissions.allow` of the chosen file and shown in that order as "Blocked", "Always ask" and "Allowed without asking", each with a count.
3. In effect lists the rules of every existing, valid file once per list, with a chip for each level that holds the rule.
4. Every shown rule is sent to `permissions_explain`. The page shows the returned sentence, any notes, "Not valid" when Claude Code would skip the rule, and "Very broad" for a risky allow rule.
5. Adding a rule: choose Allow, Ask or Block, type the rule. The draft is explained 200 ms after typing stops. The Add button is off while the draft is empty, invalid, or a change is in progress. Adding is one `arrayAdd` edit on `permissions.<list>`.
6. Removing a rule is one `arrayRemove` edit, started from the cross on its row.
7. "How sessions start" shows the registry's `permissions.*` settings other than the three lists, using the same rows as the Settings page. Advanced ones appear only when set in this file or when the advanced switch is on. "Sandbox" shows `sandbox.enabled` and every `sandbox.*` setting that is set in this file or in effect; the rest need the advanced switch.
8. When the environment's operating system is Windows, the Sandbox section says the sandbox has no effect there.
9. Managed and In effect are read-only. A file that is not valid JSON is read-only here and points to the JSON view on the Settings page.

### What the analysis says about a rule

A rule is a tool name, optionally followed by a specifier in parentheses. The analysis is in `domain/src/permissions.rs` and does not evaluate rules the way Claude Code does at run time. Which rules Claude Code leaves out was observed from the program, which the [trials with the real Claude Code](../../testing/claude-code.md) ask again.

| Result | Meaning |
|---|---|
| `valid` false | Claude Code skips it or it matches nothing: empty, unbalanced parentheses or anything after them, no tool name, a tool name that starts with a small letter or has other characters, empty parentheses, `*` in the tool name of an allow rule (except after one MCP server), parentheses after an MCP name (ask and deny rules about one tool take `parameter:value`), `:*` on a file tool, wildcards in a web search rule, or a web fetch rule without `domain:` |
| A rule needs a newer version | An ask or deny rule about a parameter of an MCP tool is read from 2.1.352 on. The analysis carries a note saying so, the change review mentions it, and Diagnostics reports the rule as skipped when the installed version is older |
| `breadth` | `exact`, `pattern` (has a wildcard), `wholeTool`, `everything` |
| `covers` | What the rule applies to, in words, per tool (shell commands, reading, editing, web fetches by domain, skills, subagents, MCP servers and tools) |
| `notes` | Pitfalls: path rules on `Write`, `Glob`, `Grep` or `NotebookEdit` that never match; a shell wildcard with no space before it; shell deny rules matching text only |
| `riskyToAllow` | Every tool; a whole shell, `Edit`, `Write`, `WebFetch`, subagent or MCP tool; or a shell rule that starts with a command from a fixed list (for example `rm`, `sudo`, `curl`, `git push`) |

### What needs confirmation

Decided by `assess_settings_change` on the file before and after, so the same rules hold for this page, the Settings form and the JSON view.

| Change | Warning | Confirmation |
|---|---|---|
| Allow rule added, risky | Danger: `permissions.broad-allow` | Yes, with a tick box |
| Rule added to any list, not valid | Warning: `permissions.invalid-rule` | No |
| Deny or ask rule added that only newer versions read | Info: `permissions.rule-needs-version` | No |
| Allow rule added, otherwise | Info: `permissions.allow-added` | No; saved at once |
| Deny or ask rule removed | Warning: `permissions.protection-removed` | Yes |
| Default mode set to `bypassPermissions` | Danger: `permissions.bypass-mode` | Yes, with a tick box |
| Default mode set to `auto` | Warning: `permissions.auto-mode` | Yes |
| Bypass guard removed, bypass prompt skipped, sandbox switched off, sandbox file isolation off | Warning or danger | Yes |

Adding a deny or ask rule, and removing an allow rule, save at once with Undo.

## Non-functional requirements

- Explanations are computed by the backend and cached by the page for as long as the rule text is the same.
- At most 500 rules are explained per request.
- Text is plain language; a rule is always shown exactly as written.

## Inputs and outputs

| Input | Output |
|---|---|
| Environment, optional project, level | Rules per list with explanation, notes and flags |
| A rule and a list | The settings file with the rule added or removed, a history entry |

## Data contracts

| Command | Arguments | Result |
|---|---|---|
| `settings_overview` | `SettingsQuery` | `SettingsOverview` |
| `registry_get` | `RegistryQuery` with kind `setting` | `RegistryView` |
| `permissions_explain` | `ExplainRulesArgs` (`RuleQuery[]` with `RuleList`) | `RuleReport[]` (`RuleAnalysis` with `RuleBreadth`, `explanation`) |
| `config_preview`, `config_commit` | `ChangeRequest` with `JsonEdit` `arrayAdd`, `arrayRemove`, `set`, `remove` | `ChangePreview`, `CommitResult` |

## Dependencies

Settings (layers and rows), Projects, the capability registry, the change flow, History.

## Edge cases

- Adding a rule that is already in the list changes nothing and writes nothing.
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

The add-rule review dialog is in the dialog accessibility audit (`accessibility-dialogs.spec.ts`).

## Not built

- Editing a rule in place, or moving it between lists: remove and add again.
- Testing a rule against a sample command or path.
- Reordering. Position has no meaning: deny wins over ask, ask over allow.
