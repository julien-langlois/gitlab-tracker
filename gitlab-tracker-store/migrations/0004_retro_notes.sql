-- v4: the team notes of the Retro page (Keep / Change / Try), by project and
-- milestone, in the order they were written. Kept on this machine only.
CREATE TABLE retro_notes (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    project   INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    milestone TEXT    NOT NULL,
    kind      TEXT    NOT NULL CHECK (kind IN ('keep', 'change', 'try')),
    text      TEXT    NOT NULL
);
CREATE INDEX retro_notes_by_milestone ON retro_notes (project, milestone);
