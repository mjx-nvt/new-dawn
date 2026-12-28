-- 0.13.9 (D-110): Minutes sent, a meeting's one project, and a project's emails (New Dawn's own
-- mailbox). Additive only: new columns and indexes; existing rows are given values for them, and
-- nothing is rewritten or removed.

-- The owner's tick: when they marked the minutes sent (ISO-8601, UTC); NULL = not yet.
ALTER TABLE meeting ADD COLUMN minutes_sent_at TEXT;

-- A meeting is in one project (or none), and who put it there: you | series | agent (checked in
-- Rust); NULL = never set, so the Projects agent may fill it in. A project deleted leaves its
-- meetings without one.
ALTER TABLE meeting ADD COLUMN project_id TEXT REFERENCES project (id) ON DELETE SET NULL;
ALTER TABLE meeting ADD COLUMN project_by TEXT;
CREATE INDEX idx_meeting_project ON meeting (project_id, held_on) WHERE project_id IS NOT NULL;

-- A meeting the Projects agent linked to exactly one project keeps it; one linked to several gets
-- none (the owner picks). project_meeting stays as it is, no longer read or written.
UPDATE meeting
SET project_id = (SELECT pm.project_id FROM project_meeting pm JOIN project p ON p.id = pm.project_id WHERE pm.meeting_id = meeting.id),
    project_by = 'agent'
WHERE (SELECT count(*) FROM project_meeting pm JOIN project p ON p.id = pm.project_id WHERE pm.meeting_id = meeting.id) = 1;

-- An email's project. Its conversation is the emails that share its thread_key (the subject
-- without Re:/Fwd: and the like, folded; '' = not worked out yet): filing one files them all. A
-- project deleted takes its emails first (in Rust); SET NULL only backs that up.
ALTER TABLE email_item ADD COLUMN project_id TEXT REFERENCES project (id) ON DELETE SET NULL;
ALTER TABLE email_item ADD COLUMN thread_key TEXT NOT NULL DEFAULT '';
-- Who it was sent to, as the mail says.
ALTER TABLE email_item ADD COLUMN recipients TEXT NOT NULL DEFAULT '';
-- The owner's address when they forwarded it by hand (sender and date are then the original's);
-- '' = not forwarded, or the original couldn't be read.
ALTER TABLE email_item ADD COLUMN forwarded_by TEXT NOT NULL DEFAULT '';
-- Why it waits in the Inbox although it was meant for a project ("For CTSO, which is archived").
ALTER TABLE email_item ADD COLUMN note TEXT NOT NULL DEFAULT '';
-- When the owner opened it (NULL = unread), and when the Email reading agent read it (NULL = not
-- read yet: an email from the mailbox waits for Read with AI).
ALTER TABLE email_item ADD COLUMN read_at TEXT;
ALTER TABLE email_item ADD COLUMN agent_at TEXT;

-- Every email kept so far was given by the owner and read by the agent at once.
UPDATE email_item SET read_at = created_at, agent_at = created_at;

CREATE INDEX idx_email_item_project ON email_item (project_id, thread_key) WHERE project_id IS NOT NULL;
CREATE INDEX idx_email_item_thread ON email_item (thread_key);
CREATE INDEX idx_email_item_unread ON email_item (created_at) WHERE read_at IS NULL;
