-- 0.13.0 (D-102): tags become entities — what a meeting, project or task is about, usually a
-- company. Renames only: every row and value stays. The tag schema (0045–0048) reached no released
-- library, so nothing reads the old names.
ALTER TABLE tag RENAME TO entity;
DROP INDEX idx_tag_name;
DROP INDEX idx_tag_brand;
DROP INDEX idx_tag_meeting_type;
CREATE UNIQUE INDEX idx_entity_name ON entity (name COLLATE NOCASE) WHERE archived = 0;
CREATE INDEX idx_entity_brand ON entity (brand_id);
CREATE INDEX idx_entity_meeting_type ON entity (meeting_type_id);
-- The palette token names ("tag-1" … "tag-8" → "entity-1" … "entity-8", tokens.css).
UPDATE entity SET color = 'entity-' || substr(color, 5) WHERE color LIKE 'tag-%';

ALTER TABLE meeting RENAME COLUMN tag_id TO entity_id;
ALTER TABLE project RENAME COLUMN tag_id TO entity_id;
ALTER TABLE task RENAME COLUMN tag_id TO entity_id;
ALTER TABLE person_origin RENAME COLUMN tag_id TO entity_id;
DROP INDEX idx_meeting_tag;
DROP INDEX idx_project_tag;
DROP INDEX idx_task_tag;
DROP INDEX idx_person_origin_tag;
CREATE INDEX idx_meeting_entity ON meeting (entity_id, held_on);
CREATE INDEX idx_project_entity ON project (entity_id);
CREATE INDEX idx_task_entity ON task (entity_id);
CREATE INDEX idx_person_origin_entity ON person_origin (entity_id);

ALTER TABLE person RENAME COLUMN tags TO entities;
ALTER TABLE company RENAME COLUMN tags TO entities;

-- The CRM's Entities field on People and Companies (records::standard) follows its column; its
-- options carry the entities' colours. And the one-time "show the column" flag keeps its value.
UPDATE field_meta
SET name = 'entities', label = 'Entities', column_name = 'entities', icon = 'IconBriefcase',
    description = 'The entities of their meetings — kept by New Dawn',
    options_json = replace(options_json, '"tag-', '"entity-'),
    updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
WHERE name = 'tags' AND is_custom = 0
  AND object_id IN (SELECT id FROM object_meta WHERE name_singular IN ('person', 'company'));
UPDATE setting SET key = 'entities_column_shown' WHERE key = 'tags_column_shown';
