# MCP servers

Status: describes the feature as built.

Code: `apps/desktop/src/features/mcp`; `crates/application/src/mcp.rs` and the MCP parts of `api.rs`.

## Purpose

Show every MCP server Claude Code would load for you and a project, and add, change, remove, approve, copy and share them without ever showing a stored credential.

## Functional requirements

The page lists servers in groups by whom they belong to (yours in every project, yours in this project, the project's, your organisation's), each with its count. A row shows the name, the command or address on one line (shortened in the middle when long) and one state (replaced, turned off, waiting for approval, or what the check found), under the name in a narrow window, with the one thing there is to do about it (approve or refuse a waiting project server, "Turn on" one that is turned off, or "Sign in"); it opens to the details, which hold the text in full, whether the server is approved, and the other actions. The check is summed up in one line that counts every listed server by the state its row shows. Servers the check found that the page does not list stand below the groups. The project's `.mcp.json` has a row of its own, "Shared server file", with "Edit as text". "Check connections" is at the top; import and export are in the "..." menu there.

1. Servers are read from your entries and per-project entries in `~/.claude.json`, the project's `.mcp.json` and the organisation's file. Values of variables and headers are masked, also when they are given to the program with `-H`, `--header`, `-e` or `--env`. No screen runs `claude mcp add` (the app adds servers with `mcp add-json`). As a safeguard of the command runner, an `mcp add` sent to `claude_manage` is masked all the same: the values of its `-H`, `--header`, `-e` and `--env` (several after one option, and `--header=…` alike) and of those options in the server's command line after `--` are hidden with their names kept, in the command line shown and in what the command prints. The same letters of other `claude` commands are left alone.
2. A project server is approved or turned off through the local settings file. Approving also takes the name out of the other settings files that turn it off, each after a review. When your organisation turns it off, the app says so. When Claude Code's own record does, the app offers `claude mcp reset-project-choices`, which makes Claude Code ask again about every server of the project.
3. A server of yours that was turned off inside Claude Code cannot be turned on here, because Claude Code has no command for it; the row says to use `/mcp`.
4. Adding refuses a name already taken at the chosen level. A shared file never receives a credential written out: the form, a change, a copy and an import refuse it or write a `${VARIABLE}` reference. A `.mcp.json` saved as text, or put back from History, is the person's own writing: what it newly writes out is named per server in the review and has to be confirmed; a value that was there already is not asked about again.
5. A change to a server, and how a kept one is removed and added again, is described in [security.md](../../architecture/security.md#changing-an-mcp-server). A change or a move is refused before anything is removed when one of its commands could not be started: a very large entry, or an npm install of Claude Code asked to work in a network folder.
6. A server can be copied or moved between your entries, one project's entries and a project's `.mcp.json`. Its values stay in the backend. A copy into a shared file has references, listed before the review, in place of every variable and header value other than `true`, `false` and short numbers, and of every credential. The same goes for a value given to the program with `-H`, `--header`, `-e` or `--env`. Only a value that is wholly `$NAME` or `${NAME}`, optionally after `Bearer`, `Basic` or `Token`, is kept as a reference. A copy is refused when a credential would remain. Moving is refused when that would lose values. A copy to a private level runs `claude mcp add-json`, and a move removes the original only after that succeeded.
7. The servers of one level can be exported to a file with references in place of values, also from a file that is read-only; an export is refused when a credential would remain. A file of servers, or a `.mcp.json`, can be imported: the servers are listed with references in place of credentials and each is added by the user.
8. The connection check is described in [status-line.md](status-line.md). Its result hides the same values the list does.
9. Before one of your own servers is added, changed or copied with a credential written out on macOS, Linux or WSL, or with characters that cannot be seen, the app says so and waits for a second press.
10. A server the check reports as needing a sign-in shows `claude mcp login <name>` ready to copy, the name quoted for the shell of the chosen environment (PowerShell on Windows, a POSIX shell elsewhere). The command is in the server's details, which "Sign in" on its row opens. The folder to run it in is added for a server of a project, and for WSL says that it is typed inside the distribution. Servers the check found that the page does not list get the same command.
11. A server reached over HTTP or SSE has **Sign out**, which runs `claude mcp logout <name>` after a dialog says that the stored sign-in is deleted. It is not offered for a replaced server, or for one with an `Authorization` header of its own.
12. A file that cannot be read is named, with the way to it: a settings file (which decides what is approved) by "Fix it as text" on the Claude settings page, the project's `.mcp.json` by the same button, which opens its text on this page. `~/.claude.json` is named without a button, because it holds sign-in data and is not opened as text. An empty list then says "No servers in the files that can be read."
13. A name that starts with a hyphen is refused when a server is added or imported. For such a name already in a file, the backend runs no `claude` command that takes it, because it would be read as an option.

## Data contracts

`mcp_list`, `mcp_check`, `mcp_plan_edit`, `mcp_plan_copy`, `mcp_export`, `mcp_import`, `mcp_cautions`, and the streams `mcpEdit` and `mcpCopy`.

## Acceptance criteria and testing

| Criterion | Covered by |
|---|---|
| 1 | `mcp.rs` masking tests; `tests_commands::a_typed_add_command_hides_every_header_and_variable_value`, `a_typed_value_is_not_shown_in_the_run_or_in_what_it_prints` |
| 2 | `tests_mcp_hooks::a_turned_off_project_server_says_where`; `features/mcp/decide.test.ts`; journey "approving a server turned off in your own settings turns it back on" |
| 5 | `tests_mcp_hooks::a_server_is_not_removed_when_it_could_not_be_added_again`, `a_move_is_not_started_when_either_half_could_not_run`; `command_line.rs` tests; `tests/processes.rs` `what_is_accepted_for_a_cmd_shim_really_arrives` (Windows) |
| 4 | `tests_mcp_hooks::a_taken_name_is_refused_at_the_level_it_is_taken`, `a_shared_file_may_not_hold_a_credential_anywhere`, `a_key_written_into_the_shared_file_as_text_is_warned_about`, `what_the_shared_file_held_already_and_references_are_not_warned_about_again` |
| 6 | `tests_mcp_hooks` (copying, `a_value_given_to_a_header_or_variable_flag_is_not_shared`); journey "a server is copied into the project's shared file" |
| 8, 9 | `tests_commands` |
| 7 | `tests_mcp_hooks::exported_servers_leave_credentials_out_and_read_back`; journey "servers from a file are listed without credentials and added" |
| 10, 11 | `features/mcp/signin.test.ts`; `api.rs` test `management_allow_list`; journey "check MCP connections: the servers are named first, then each shows its result" |
| 12 | Journeys in `broken-files.spec.ts` |
| 13 | `tests_mcp_hooks::a_name_that_reads_as_an_option_is_never_passed_to_claude`; `mcp.rs` test `checks_entries` |

## Not built

- Logs of a server.
- Signing in from the app. `claude mcp login` opens a browser, may need a terminal to paste an answer into, and prints an address that must not be written to a log, so the app shows the command and leaves running it to you.
- Turning a server you keep on or off.

Adding, copying and signing out have not been run against a real `claude`.
