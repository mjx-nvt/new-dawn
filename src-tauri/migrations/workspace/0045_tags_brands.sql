-- 0.13.0 (plan v6, D-097/D-098): the library's brands and tags. Additive only: two new tables and
-- two nullable columns. Workspaces are gone; a tag says what a meeting (or a project) is about.

-- A document identity. In 0.13.0 there is one, mirroring the brand pack the library came from
-- (its files stay the source until 0.13.1, when `tokens_json` becomes it).
--   is_default   the brand of a tag-less meeting; one at most
--   tokens_json  0.13.1: logo, colours, fonts, header, footer, signature, labels (JSON)
CREATE TABLE brand (
    id           TEXT PRIMARY KEY,
    name         TEXT NOT NULL,
    organisation TEXT NOT NULL DEFAULT '',
    is_default   INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    tokens_json  TEXT NOT NULL DEFAULT '{}',
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE UNIQUE INDEX idx_brand_one_default ON brand (is_default) WHERE is_default = 1;

-- A label with a colour and a brand ("VIFC", "Personal"). A meeting has one tag or none; the tag's
-- brand styles its minutes. A brand with tags (archived ones too) can't be deleted: no ON DELETE.
--   color            a tag palette token name ("tag-1" … "tag-8")
--   meeting_type_id  preselected when a meeting is started with this tag
CREATE TABLE tag (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    color           TEXT NOT NULL,
    brand_id        TEXT NOT NULL REFERENCES brand (id),
    meeting_type_id TEXT REFERENCES meeting_type (id) ON DELETE SET NULL,
    archived        INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1)),
    created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE UNIQUE INDEX idx_tag_name ON tag (name COLLATE NOCASE) WHERE archived = 0;
CREATE INDEX idx_tag_brand ON tag (brand_id);
CREATE INDEX idx_tag_meeting_type ON tag (meeting_type_id);

-- One tag per meeting; a project's tag also covers its PM side (pm_project is 1:1 with project).
ALTER TABLE meeting ADD COLUMN tag_id TEXT REFERENCES tag (id) ON DELETE SET NULL;
ALTER TABLE project ADD COLUMN tag_id TEXT REFERENCES tag (id) ON DELETE SET NULL;
CREATE INDEX idx_meeting_tag ON meeting (tag_id, held_on);
CREATE INDEX idx_project_tag ON project (tag_id);
