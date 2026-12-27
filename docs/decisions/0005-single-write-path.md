# 0005. One write path; history stores content; no file locks

Status: accepted. Date: 2026-11-17.

## Context

Many pages change configuration. If each wrote files its own way, backup, validation, conflict detection and warnings about risky changes would be implemented, and forgotten, many times.

## Decision

1. **One path.** In the frontend every save calls `changes.apply(request, …)`. In the backend every write goes through `ConfigService`: load with a revision (a hash of the content), check access policy, plan the edit, validate, assess whether it weakens protection, record history, write atomically.
2. **Preview and commit are separate calls.** The preview returns the diff and any warnings and writes nothing. The commit carries the revision it was planned against and fails with a conflict if the file has changed since.
3. **Risky changes need confirmation.** If the assessment finds the change loosens security, the commit fails with `ConfirmationRequired` unless the request states the user confirmed after seeing the reasons.
4. **History is written first and stores the before and after content itself.** There is no separate backup store to keep consistent with it. Restoring an entry is an ordinary edit through the same path, so it is checked, confirmed when it weakens protection, and recorded like any other.
5. **No file locks.** The file is touched only for the final rename; the revision check covers the time between reading and writing. Claude Code does not take locks on these files either, so a lock would protect against no one while risking stale lock files.

## Alternatives

- **Advisory locks.** See point 5.
- **A backups table referenced by history.** Two tables that must agree, for no benefit.

## Consequences

- A new feature gets backup, conflict detection, review and undo by using the path, and cannot skip them without adding a visibly different one.
- History contains whatever the files contained, including credentials. It is kept local, never exported as a whole (a user can save one earlier version, confirmed first if it looks like it holds a credential), and its summaries are redacted. It is kept until the user deletes it, by age or entirely, from the History page, or for a retention the user chooses (applied when the app starts).
- An operation that touches several files, such as renaming a skill with everything in its folder, records one entry per file through this same path, grouped as a batch. Undoing the batch restores each entry through the same path again, so nothing about a multi-file change skips the checks.
