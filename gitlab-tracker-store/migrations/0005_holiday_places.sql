-- v5: where people of a project work from when it is not where the team does
-- (Settings › This project › Availability), for the public holidays of the
-- Availability page: a country, or `country/region` (`ma`, `ch/ch-ge`).
CREATE TABLE holiday_places (
    project INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    login   TEXT    NOT NULL,
    place   TEXT    NOT NULL,
    PRIMARY KEY (project, login)
);
