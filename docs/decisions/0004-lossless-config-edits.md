# 0004. Configuration edits on a syntax tree, verified, with a flagged fallback

Status: accepted. Date: 2026-11-17.

## Context

Users' settings files contain comments, their own formatting, and keys the app has never heard of. Parsing to a value and writing it back would discard all three. Unknown fields must never be silently deleted, and comments and formatting are kept where tooling allows.

## Decision

1. Edits are expressed as operations on a path: `set`, `remove` (which also removes parents it empties), `arrayAdd`, `arrayRemove`.
2. They are applied to a **concrete syntax tree** (`jsonc-parser`), so bytes outside the edited node are untouched.
3. Every result is **verified**: the same operations are applied to the plain parsed value, and the edited text must parse to exactly that. A mismatch means the tree edit is discarded.
4. On a mismatch, or for input the tree editor cannot handle, the file is re-serialised from the value and the result is marked `reformatted`, which the review dialog shows. Unknown keys survive either way; only layout and comments are at stake in the fallback.
5. A file that does not parse is never written. The app offers the raw editor and restore from history.

Markdown documents with frontmatter follow the same idea: field edits touch only the affected lines and leave the body and unknown fields alone.

## Alternatives

- **Round-trip through `serde_json` with key order preserved.** Keeps unknown keys, loses comments and layout.
- **Text patching with regular expressions.** Fragile, and unsafe on nested structures.

## Consequences

- A user's file changes only where they asked.
- Two implementations of each operation (tree and value) must agree; that agreement is the safety check and is covered by tests.
