-- v6: the ticket of an MR chosen by hand, over the one detected in its title or
-- description (`ticket` NULL: the MR has no ticket). By tracker name: a project
-- moved to another tracker ignores the choices made for the old one. Kept on
-- this machine only; GitLab and the tracker are not changed.
CREATE TABLE ticket_choices (
    project   INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    mr_id     TEXT    NOT NULL,
    tracker   TEXT    NOT NULL,
    ticket    TEXT,
    chosen_at TEXT    NOT NULL,
    PRIMARY KEY (project, mr_id)
);
