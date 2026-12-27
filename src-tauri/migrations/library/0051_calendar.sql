-- 0.13.2 (D-104): upcoming meetings from the owner's calendars. Each connected account is read
-- through its private calendar link (Google's secret iCal address, Outlook's published ICS link).
-- The link itself is never stored here: it sits in `calendar-links.json` beside the databases, out of
-- backups. Events are not copied into the library either; they are read again on each refresh.
-- Additive only: one table, one nullable column and its index.
CREATE TABLE calendar_account (
    id         TEXT PRIMARY KEY,
    provider   TEXT NOT NULL CHECK (provider IN ('google', 'outlook')),
    -- The account's address, as the owner typed it: its name in New Dawn, and how Google's feed
    -- says the owner declined (an attendee with this address).
    email      TEXT NOT NULL,
    -- The entities this account's meetings may use, a JSON array of entity ids; empty = any.
    entity_ids TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(entity_ids) AND json_type(entity_ids) = 'array'),
    -- The last refresh that read the link, and what went wrong at the last one (NULL = nothing).
    checked_at TEXT,
    problem    TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- The calendar occurrence a meeting was recorded from ("<event uid>@<start unix seconds>"), so its
-- Upcoming row says Recorded and links to it.
ALTER TABLE meeting ADD COLUMN calendar_event TEXT;
CREATE INDEX idx_meeting_calendar_event ON meeting (calendar_event) WHERE calendar_event IS NOT NULL;
