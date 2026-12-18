-- v7: the tickets the tracker said it cannot give: none by that number
-- (`no_access` 0, a 404) or one out of the key's reach (`no_access` 1, a 403).
-- The MRs naming them are known at startup without asking the tracker again;
-- the app asks again once `checked_at` is a day old. By tracker name, as
-- ticket_choices.
CREATE TABLE ticket_misses (
    project    INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    tracker    TEXT    NOT NULL,
    ticket     TEXT    NOT NULL,
    no_access  INTEGER NOT NULL,
    checked_at TEXT    NOT NULL,
    PRIMARY KEY (project, tracker, ticket)
);
