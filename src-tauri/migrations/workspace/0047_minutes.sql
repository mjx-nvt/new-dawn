-- 0.13.0 (plan v6, D-099): the minutes as an editable document — made from the summary, edited on
-- A4 pages in the app, printed to PDF. Additive only: two new tables. doc_json is last in both: it is
-- large, and columns after it would live in its overflow pages.

-- One per meeting, made the first time its minutes are opened.
--   brand_id    the brand they're styled in (NULL: the meeting's tag's brand, else the default)
--   labels      'en_vi' · 'en' · 'vi' — the language of the headings and field names
--   source      'generated' (made from the summary; remade when it changes) · 'edited' (by the owner)
--   summary_at  the summary's updated_at they were made from
--   doc_json    the document (the editor's JSON)
CREATE TABLE minutes (
    meeting_id TEXT PRIMARY KEY REFERENCES meeting (id) ON DELETE CASCADE,
    brand_id   TEXT REFERENCES brand (id) ON DELETE SET NULL,
    labels     TEXT NOT NULL DEFAULT 'en_vi' CHECK (labels IN ('en_vi', 'en', 'vi')),
    source     TEXT NOT NULL DEFAULT 'generated' CHECK (source IN ('generated', 'edited')),
    summary_at TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    doc_json   TEXT NOT NULL
);
CREATE INDEX idx_minutes_brand ON minutes (brand_id);

-- What the minutes were before a regeneration, a labels change or a restore (the last 10 a meeting),
-- with the brand and labels they were made in, so a restore brings those back too.
CREATE TABLE minutes_version (
    id         TEXT PRIMARY KEY,
    meeting_id TEXT NOT NULL REFERENCES meeting (id) ON DELETE CASCADE,
    brand_id   TEXT REFERENCES brand (id) ON DELETE SET NULL,
    labels     TEXT NOT NULL DEFAULT 'en_vi' CHECK (labels IN ('en_vi', 'en', 'vi')),
    reason     TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    doc_json   TEXT NOT NULL
);
CREATE INDEX idx_minutes_version_meeting ON minutes_version (meeting_id, created_at);
CREATE INDEX idx_minutes_version_brand ON minutes_version (brand_id);
