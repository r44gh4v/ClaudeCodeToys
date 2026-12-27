-- Application-owned data only. Claude Code's own files stay the source of
-- truth for Claude Code's settings.

CREATE TABLE preferences (
    key   TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL            -- JSON
) STRICT;

CREATE TABLE projects (
    id             TEXT PRIMARY KEY NOT NULL,
    environment    TEXT NOT NULL,
    path           TEXT NOT NULL,
    name           TEXT NOT NULL,
    favorite       INTEGER NOT NULL DEFAULT 0,
    last_opened_at TEXT,
    dir_exists     INTEGER NOT NULL DEFAULT 1,
    has_claude_dir INTEGER NOT NULL DEFAULT 0,
    has_claude_md  INTEGER NOT NULL DEFAULT 0,
    has_mcp_json   INTEGER NOT NULL DEFAULT 0,
    UNIQUE (environment, path)
) STRICT;

-- Every configuration change, with the content needed to undo it.
CREATE TABLE change_history (
    id            TEXT PRIMARY KEY NOT NULL,
    at            TEXT NOT NULL,   -- RFC 3339, UTC
    environment   TEXT NOT NULL,
    path          TEXT NOT NULL,
    kind          TEXT NOT NULL,   -- created | modified | deleted | restored
    feature       TEXT NOT NULL,
    summary       TEXT NOT NULL,   -- redacted
    lines_added   INTEGER NOT NULL,
    lines_removed INTEGER NOT NULL,
    before_text   TEXT,            -- NULL: the file did not exist
    after_text    TEXT             -- NULL: the file was deleted
) STRICT;

CREATE INDEX change_history_at ON change_history (at DESC);
CREATE INDEX change_history_file ON change_history (environment, path, at DESC);

-- Latest capability registry per environment.
CREATE TABLE registry_snapshots (
    environment TEXT PRIMARY KEY NOT NULL,
    cli_version TEXT,
    created_at  TEXT NOT NULL,
    payload     TEXT NOT NULL      -- JSON RegistrySnapshot
) STRICT;

-- Differences recorded when discovery found something new.
CREATE TABLE registry_changes (
    id           TEXT PRIMARY KEY NOT NULL,
    environment  TEXT NOT NULL,
    created_at   TEXT NOT NULL,
    payload      TEXT NOT NULL,    -- JSON RegistryDiff
    acknowledged INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE INDEX registry_changes_env ON registry_changes (environment, created_at DESC);
