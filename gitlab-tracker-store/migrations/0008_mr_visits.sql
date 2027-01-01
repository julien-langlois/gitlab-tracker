-- v8: when each MR was last opened (its page in the window, or on GitLab from
-- here), the moment up to which its activity was known then, and the head commit
-- its branch had: what is new since is worked out from the MR's own dates. Kept
-- on this machine only.
CREATE TABLE mr_visits (
    project    INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    mr_id      TEXT    NOT NULL,
    visited_at TEXT    NOT NULL,
    seen_until TEXT    NOT NULL,
    head       TEXT,
    PRIMARY KEY (project, mr_id)
);
