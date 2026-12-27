-- 0.13.0 (plan v6, D-097): who is in which meeting, as rows. Until now only names inside the
-- summary's JSON and the named voices said so; People's Tags column (the tags of the meetings a
-- person is in) and the CRM's calendar read these instead. Additive only: two new link tables.

-- Kept by the app: rebuilt for a meeting when its summary's people or its voices' names change.
--   role  'attendee' (in the minutes) · 'involved' (named, not attending) · 'voice' (a named voice)
CREATE TABLE meeting_person (
    meeting_id TEXT NOT NULL REFERENCES meeting (id) ON DELETE CASCADE,
    person_id  TEXT NOT NULL REFERENCES person (id) ON DELETE CASCADE,
    role       TEXT NOT NULL CHECK (role IN ('attendee', 'involved', 'voice')),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (meeting_id, person_id, role)
);
CREATE INDEX idx_meeting_person_person ON meeting_person (person_id);

-- Where a person came from: the tag of the workspace they were in before the library (0.13.0's
-- upgrade). Shown in their Tags column beside their meetings' tags.
CREATE TABLE person_origin (
    person_id  TEXT NOT NULL REFERENCES person (id) ON DELETE CASCADE,
    tag_id     TEXT NOT NULL REFERENCES tag (id) ON DELETE CASCADE,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (person_id, tag_id)
);
CREATE INDEX idx_person_origin_tag ON person_origin (tag_id);
