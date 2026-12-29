# Conversations

Code: `apps/desktop/src/features/conversations/`, `crates/application/src/conversations.rs`, `crates/domain/src/conversations.rs`.

## Purpose

Find a recent conversation and continue it in a terminal.

## Functional requirements

1. `conversations_list` takes an environment, the shell the command will be pasted into, and a number of rows (1 to 2000). It returns the most recently written transcripts first, and how many there are. A session found in more than one folder is listed once, as its latest copy.
2. Transcripts are `<configuration folder>/projects/<folder>/<session>.jsonl`. Subagent transcripts are not listed.
3. A row holds the session id, the folder it ran in, when it was last written, the model of its latest response, its size, and the command that continues it.
4. The command changes to the folder and then runs `claude --resume <id>`, quoted for PowerShell, Command Prompt or a POSIX shell. There is none when the folder is not known, is not a full path, or the id holds anything but letters, digits, hyphens and underscores.
5. The page shows 50 rows and adds 50 at a time. A row on screen is the project's name (the folder's name where it is not a registered project) and the time, the model and the folder below it, and "Copy command"; the command itself and the size are in the row's details.
6. A projects folder that cannot be read is an error. A project folder or file inside it that cannot be read is counted, and the page says the list may be incomplete.
7. When only the end of a transcript names a folder, it is used only if that folder, or one above it, matches the name of the transcript's `projects` folder.

## Non-functional requirements

- Only the listed files are opened: at most the first 64 KiB and the last 128 KiB of each.
- Only the folder and the model name are taken from a file. No message text is returned, stored or logged.
- The transcript format is internal to Claude Code. What cannot be recognised is left blank.

## Acceptance criteria and tests

| Criterion | Test |
|---|---|
| Order, count, subagents, limit, no message text | `tests_history_search::conversations_are_listed_without_a_word_of_them` |
| Folder and model from the ends of a file, unknown formats | `domain/src/conversations.rs` tests |
| Copies listed once, unreadable folders | `tests_history_search::a_conversation_copied_into_another_folder_is_listed_once`, `conversations_that_cannot_be_read_are_not_reported_as_none` |
| Command quoting and refusal | `conversations::tests::the_command_goes_to_the_folder_first` |
| Only the ends of a file are read | `fs::tests::only_the_ends_of_a_file_are_read` |
| The page | Journey "past conversations can be picked up again, without showing what was said" |

## Not tested

A command pasted into a real terminal. Reading through a real WSL share.
