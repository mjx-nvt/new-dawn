-- 0.12.7 (D-093): who spoke. Additive only: two new tables and one nullable column.

-- The voices found in a meeting's recording: Speaker 1, 2… in order of first word, and who each
-- one is once known — a person (named by the owner, or recognised by voice), or the owner.
--   state   'unknown'  (no one sounds like it) · 'proposed' (sounds like person_id, unconfirmed)
--           'auto'     (recognised by voice)   · 'named'    (the owner said who it is)
--           'ignored'  (not a person, or not worth naming: no label, not asked again)
--   score   the cosine of the best match when recognised or proposed
--   print   the voice's print (f32 little-endian), from the model in `model`
--   turns_json  when it spoke: [[start_ms, end_ms], …] — lines are matched to voices from these,
--               again after a re-transcription
CREATE TABLE meeting_speaker (
    id         TEXT PRIMARY KEY,
    meeting_id TEXT NOT NULL REFERENCES meeting (id) ON DELETE CASCADE,
    n          INTEGER NOT NULL,
    person_id  TEXT REFERENCES person (id) ON DELETE SET NULL,
    owner      INTEGER NOT NULL DEFAULT 0 CHECK (owner IN (0, 1)),
    state      TEXT NOT NULL DEFAULT 'unknown'
               CHECK (state IN ('unknown', 'proposed', 'auto', 'named', 'ignored')),
    score      REAL,
    print      BLOB NOT NULL,
    model      TEXT NOT NULL,
    turns_json TEXT NOT NULL DEFAULT '[]',
    talk_ms    INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (meeting_id, n),
    CHECK (owner = 0 OR person_id IS NULL)
);

CREATE INDEX idx_meeting_speaker_person ON meeting_speaker (person_id);

-- What the app remembers of a voice, for the next meetings: up to five prints a person (the
-- newest), one each time the owner names or confirms them. person_id NULL = the owner (learned
-- from the microphone of calls). Deleting the person deletes their prints; deleting the meeting
-- keeps them.
CREATE TABLE voice_print (
    id         TEXT PRIMARY KEY,
    person_id  TEXT REFERENCES person (id) ON DELETE CASCADE,
    meeting_id TEXT REFERENCES meeting (id) ON DELETE SET NULL,
    model      TEXT NOT NULL,
    print      BLOB NOT NULL,
    talk_ms    INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_voice_print_person ON voice_print (person_id, model);
CREATE INDEX idx_voice_print_meeting ON voice_print (meeting_id);

-- The voice that said a line (NULL = not known); the 'you'/'them' channel stays in `speaker`.
ALTER TABLE transcript_segment ADD COLUMN speaker_id TEXT REFERENCES meeting_speaker (id) ON DELETE SET NULL;

CREATE INDEX idx_transcript_segment_speaker ON transcript_segment (speaker_id);
