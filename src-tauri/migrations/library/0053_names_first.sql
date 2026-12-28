-- 0.13.8 (D-109): who spoke, the Meetily way. Additive only: two new columns, nothing rewritten.

-- A line whose voice the owner chose by hand (1): kept when the meeting's voices are found again,
-- moved to the voice that took over its old voice's turns.
ALTER TABLE transcript_segment ADD COLUMN speaker_fixed INTEGER NOT NULL DEFAULT 0 CHECK (speaker_fixed IN (0, 1));

-- The summary waits for the meeting's voices to be named until this time (ISO-8601, UTC), then
-- runs by itself; NULL = not waiting.
ALTER TABLE meeting ADD COLUMN names_wait_until TEXT;
CREATE INDEX idx_meeting_names_wait ON meeting (names_wait_until) WHERE names_wait_until IS NOT NULL;
