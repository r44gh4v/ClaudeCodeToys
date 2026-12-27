# Hooks reference (test page)

> This page was written for this project's tests. It follows the layout of
> Anthropic's hooks reference and names real hook events, but every sentence
> in it is this project's own. It is not complete.

## How hooks are set up

### Settings files

Headings outside the "Hook events" section are not events.

## Hook events

### SessionStart

Runs when a session begins or is picked up again.

### UserPromptSubmit

Runs when you send a message, before Claude reads it.

### PreToolUse

Runs before a tool is used, and can stop it.

| Field | Meaning |
| :-- | :-- |
| `tool_name` | Tables under an event are not part of its description |

### PostToolUse

Runs after a tool has finished without an error.

### PreModelSwitch

Runs before the session changes to another model.

### PostModelSwitch

Runs after the session has changed to another model.

### Stop

Runs when Claude has finished answering.

### SessionEnd

Runs when a session closes.

### matcher patterns

A heading that is not written like an event name is skipped.

## Hook output

### Exit codes

Headings after the section are not events either.
