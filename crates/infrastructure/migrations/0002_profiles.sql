-- Saved profiles: named fragments of settings. Built-in profiles are code.
CREATE TABLE profiles (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    settings    TEXT NOT NULL,     -- JSON object
    updated_at  TEXT
) STRICT;
