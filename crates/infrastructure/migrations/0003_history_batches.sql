-- A change that touches several files, such as renaming a skill with
-- everything in its folder, records one entry per file. Its entries share a
-- batch id, so they are shown and undone together. NULL for a change of
-- one file, which is every entry recorded before this migration.
ALTER TABLE change_history ADD COLUMN batch TEXT;

CREATE INDEX change_history_batch ON change_history (batch) WHERE batch IS NOT NULL;

-- The Unix permission bits of a file a change deleted or created, so that
-- bringing it back keeps a script runnable. NULL where there are none to
-- keep: on Windows, for edits, and for entries recorded earlier.
ALTER TABLE change_history ADD COLUMN mode INTEGER;
