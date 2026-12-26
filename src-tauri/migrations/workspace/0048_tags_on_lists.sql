-- 0.13.0 (plan v6, D-097): tags reach People, Companies and Tasks. Additive only: three
-- columns and one index; nothing is rewritten here (the app fills the derived ones at open).

-- Kept by the app (people::refresh_tags), never typed: a JSON array of tag ids — the tags of the
-- meetings a person is in (meeting_person) and the tag of the workspace they came from
-- (person_origin). A MULTI_SELECT field in the CRM whose options are the tags; read-only there.
ALTER TABLE person ADD COLUMN tags TEXT NOT NULL DEFAULT '[]';

-- Kept by the app likewise: the union of the company's people's tags.
ALTER TABLE company ADD COLUMN tags TEXT NOT NULL DEFAULT '[]';

-- A task's own tag, for a task with no meeting (a task from a meeting shows the meeting's tag).
-- A tag is archived, never deleted, when merged; SET NULL covers a delete all the same.
ALTER TABLE task ADD COLUMN tag_id TEXT REFERENCES tag (id) ON DELETE SET NULL;
CREATE INDEX idx_task_tag ON task (tag_id);
