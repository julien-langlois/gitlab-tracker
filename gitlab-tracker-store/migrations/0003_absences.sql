-- v3: the absences added on the Availability page (Settings › This project ›
-- Availability), by project. Only who and which days: never a reason. Days are
-- calendar dates (YYYY-MM-DD), both included.
CREATE TABLE absences (
    project   INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    login     TEXT    NOT NULL,
    first_day TEXT    NOT NULL,
    last_day  TEXT    NOT NULL,
    PRIMARY KEY (project, login, first_day)
);
