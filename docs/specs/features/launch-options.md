# Launch options

Status: describes the feature as built.

Code: `apps/desktop/src/features/cli/` (route `launch`); `crates/application/src/cli.rs`, `registry.rs`; `crates/domain/src/cli_help.rs`, `cli_help/scrub.rs`.

## Purpose

Show the commands and options the installed Claude Code accepts, let the user choose some, and give back a command line quoted for the shell they will paste it into. The app does not run the command.

## User stories

- As a beginner I can switch options on, see the command grow, and copy it.
- As a user on Windows I can get the same command quoted for PowerShell or Command Prompt.
- As an advanced user I can browse subcommands and see which options come only from documentation and are not in my version's help.
- As any user I am warned when an option removes permission checks.
- As a returning user I can save my choices under a name and bring them back.

## Functional requirements

1. The page reads registry entries of kind `cli-command`, `cli-option` and `cli-argument` for the active environment. The registry builds them from the installed version's help output, read by the parser in `domain/src/cli_help.rs`, together with documented facts.
2. A list of commands, opened from the "Command" button and filterable by name, selects the command shown. The command line and Copy stay in view while the options scroll. The choice is kept in the address (`?command=`, the command path joined by spaces; empty for `claude` itself). Each command shows how many options it has. `--help` is not listed as an option.
3. Each option row shows its name with the aliases beside it, the default and the equivalent environment variable, and marks deprecated (a warning), safety-relevant (a warning), experimental (as a quiet word). An option the documentation lists and the installed help does not says so: in its row's details, or, where nothing describes it, in place of the description ("No description yet. ..."). An empty box says "Not set" (a list, "Add a value"); the word the help uses for the value is its hover text.
4. The control for an option follows its value type:

   | Value type | Control | Sent to the backend |
   |---|---|---|
   | Boolean | Switch | `true` |
   | Unknown, absent, or optional text | Switch plus an optional value box | `null`, or the text |
   | List | "Add" opens a list editor under the name; a row with values shows how many and keeps its list open | Array of strings |
   | Enum | Choice | Text |
   | Number, integer | Number box | Number |
   | Anything else | Text box | Text |

5. Options can be filtered by name, alias or description (`?q=` gives the starting filter) and limited to the chosen ones. Changing command clears the choices and the typed values.
6. A command has one input for each value its usage line takes by position (`<name>` needed, `[name]` optional, `...` any number), in order. Each has a label in plain words (the prompt box says what it is for itself), the word "needed" or "optional", and the help's own name as hover text. The page says which needed ones are still empty, and warns when an empty one comes before a filled one. `claude` itself has a prompt box even when nothing is installed. A single value that is not repeatable, such as the prompt, is typed in the card that holds the command line; what is still missing is said there too, so that it stays beside Copy.
7. The shell is Bash/zsh, PowerShell or Command Prompt. The starting choice is PowerShell when the environment's operating system is Windows, otherwise Bash/zsh.
8. The backend composes the command on every change:
   - starts with `claude`, then the command path (letters, digits, hyphen, underscore; no leading hyphen);
   - a boolean option adds its name when `true`;
   - a list option repeats the flag once per value, so a following prompt is not taken as another value;
   - an optional-value option adds the name, and the value when one is given;
   - any other option needs a non-empty value;
   - positionals follow the options; `--` goes before the first one that begins with a dash. When a list or optional-value option is chosen, which would take the words after it, the positionals before that first dash go ahead of the options instead.
9. Quoting: an argument made only of letters, digits and `- _ . / : = @ + ,` is left bare (PowerShell also quotes `@`, `,` and a `-name` holding `.` or `:`). Bash/zsh uses single quotes. PowerShell uses single quotes and, when an argument is empty or holds a double quote or a character a batch file reads, asks for the old argument passing for that line so that Windows PowerShell and PowerShell 7 agree. A quote after a backslash in an argument with spaces is spelled differently by the two, so the line picks the spelling for the PowerShell running it; if that would expose a character a batch file reads, the line is refused and another shell suggested. Command Prompt escapes every character it reads with `^`; an argument with a line break is refused for it. PowerShell still lets an npm `claude.cmd` expand `%NAME%` inside an argument.
10. The result lists warnings, shown above the options:

    | Code | When | Severity |
    |---|---|---|
    | `cli.dangerous-flag` | The option name contains `dangerously` | Danger |
    | `cli.deprecated` | The registry marks the option deprecated | Warning |
    | `cli.unlisted-value` | The text is not in an exhaustive list of accepted values | Warning |
    | `cli.unverified-shape` | The option's shape is not understood | Info |

11. Copy puts the command line on the clipboard. Clear removes every choice and typed value.
12. **Saved commands.** "Save these choices" opens a box for a name. The command, the chosen options, the typed values and the shell can be saved under it (kept as the preference `launch.setups`, at most 100), used again and deleted. A save that holds something shaped like a password or key, or a value for an option or header named like one (also written as `Name: value`, as two arguments, or inside JSON), is refused. They are not part of the preferences export.

## Non-functional requirements

- Nothing about options is hardcoded in the page: a flag added by a newer CLI appears once the registry has it.
- The registry query is kept for five minutes.
- Composing uses the registry snapshot held for the environment's installed version. A snapshot is built only when none exists for that version.

## Inputs and outputs

| Input | Output |
|---|---|
| Environment, command path, chosen options, optional prompt, shell | Argument list, quoted command line, warnings |

## Data contracts

| Command | Arguments | Result |
|---|---|---|
| `registry_get` | `RegistryQuery` with kinds `cli-command`, `cli-option` | `RegistryView` of `CapabilityEntry` |
| `cli_compose` | `ComposeArgs` (`OptionSelection[]`, `ShellKind`) | `ComposedCommand` (`argv`, `commandLine`, `ChangeWarning[]`) |
| `environments_list` | `RefreshArgs` | `EnvironmentInfo[]`, for the default shell |
| `open_external` | `UrlArgs` | Opens the CLI reference link |

## Dependencies

Environments (which installation's help is read) and the capability registry. Building the registry may start a stopped WSL distribution and runs the CLI's help commands; that belongs to the registry, not to this page.

## Edge cases

- Claude Code is not installed: the registry still holds documented options, each saying that the help does not list it.
- A command in the address that the registry does not have shows "That command was not found".
- A command without options shows an empty state and the bare command.
- An empty list, a switched-off flag or an emptied value removes the option from the choices.
- An empty argument is quoted as an empty pair of quotes.

## Error handling

| Situation | Behaviour |
|---|---|
| Registry cannot be loaded | Error state with retry |
| Unknown option id, or an option of another command | `INVALID_INPUT` from `cli_compose`, shown as a warning notice. The command box falls back to the bare command and Copy has nothing to copy |
| Wrong value type, or an empty value where one is required | `INVALID_INPUT` naming the option |
| A number option given text that is not a number, a fraction where a whole number is asked for, or a number below the registry's minimum or above its maximum | `INVALID_INPUT` with a sentence naming the option and the limit, from `cli_compose` (`registry::check_value` in the domain, shared with the settings preview). Text that reads as a number is accepted and written as that number |
| A NUL character in any argument | `INVALID_INPUT` |

## Security implications

- The app builds text for the user to run. It starts no Claude Code session.
- Quoting is done per shell so that spaces, quotes, `$`, `;` and `%` in a value reach `claude` as one argument.
- Options that remove permission checks carry a danger warning before the command is copied.
- The command line is shown as typed. A credential typed into an option value appears in it.

## Acceptance criteria

1. Typed options compose into the expected argument list and POSIX command line, with list options repeated per value and a switched-off flag left out.
2. A dangerous flag and a value outside an exhaustive list each produce their warning.
3. An unknown option, a wrong value type and an empty required value are refused.
4. Each shell's quoting passes spaces, quotes, `$`, `;`, `%` and a trailing backslash through unchanged.
5. The help parser reads every committed help fixture without losing option lines, including the bare, upper-case-section and grouped layouts.
6. A flag the parser has never seen is read generically and reaches the registry.
7. In the page, choosing an option adds it to the command and Clear removes it.
8. With no installation, documented options are still listed and compose, with the unverified-shape notice.
9. An option of another command is refused, and a deprecated option produces its warning.
10. The default shell follows the environment's operating system.
11. A number option outside the registry's limits, not whole where it must be, or not a number is refused with a sentence naming the option; the limits themselves are allowed.
12. A command that takes values by position has an input for each, and they compose in order.
13. A command can be saved, used and deleted; one holding a credential is refused.

## Testing

| Criterion | Covered by |
|---|---|
| 1 | `application/src/cli.rs::composes_typed_options` |
| 2 | `cli.rs::warns_about_dangerous_and_unlisted_values` |
| 3 | `cli.rs::rejects_unknown_options_and_wrong_types` |
| 4 | `cli.rs::quotes_for_each_shell` |
| 5 | `domain/src/cli_help.rs` tests (`every_fixture_parses_without_losing_option_lines`, `bare_layout_reads_flags_from_body_and_usage`, `uppercase_section_layout`, `grouped_layouts`, and others) |
| 6 | `cli_help.rs::unknown_future_flag_is_parsed_generically`; `pipeline_tests::a_new_cli_version_triggers_rediscovery_and_a_change_notice` |
| 7 | Journey "build a launch command from the options the installed version offers" |
| 8 | `pipeline_tests::missing_cli_still_yields_documented_capabilities` |
| 9 | `cli.rs::refuses_an_option_of_another_command_and_warns_about_a_deprecated_one` |
| 10 | Journey "a launch command is written for PowerShell unless another shell is chosen" (`windows.spec.ts`); the other journeys run against a Linux sample. `features/cli/controls.test.ts` covers the mapping from value type to control |
| 11 | `cli.rs::checks_a_number_against_the_registry_limits`; `domain/src/registry/check.rs::numbers_are_checked_for_type_wholeness_and_limits` |
| 12 | `convert.rs::usage_lines_name_what_a_command_takes`, `cli.rs::a_value_that_looks_like_an_option_follows_two_dashes`, `positionals.test.ts`; journey "compose a command that takes values by position" |
| 13 | `preferences.rs::saved_commands_need_a_name_and_keep_no_credentials`, `setups.test.ts`; journey "save a command, bring it back, and keep passwords out" |

## Not built

- Running the command, or opening a terminal with it.
- A backend check of a text option's value against a pattern. The help output gives no limits or patterns today, so the number check applies only where a source supplies them.
