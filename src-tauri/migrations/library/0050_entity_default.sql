-- 0.13.1 (D-103): an entity owns its brand. The default moves from the brand to its entity: the
-- Default entity styles the minutes of a meeting with no entity and gives the owner's title outside
-- a meeting. Additive only: one column and its one-default index; `brand.is_default` stays (the app
-- reads it only where a brand nobody uses becomes an entity, to pass the default on).
-- Brands shared by several entities, and brands no entity uses, are sorted out by the app at open
-- (`entities::own_brands`), because their files are copied with them.
ALTER TABLE entity ADD COLUMN is_default INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1));
CREATE UNIQUE INDEX idx_entity_one_default ON entity (is_default) WHERE is_default = 1;

-- The default brand's entity (its oldest active one, if several share the brand) becomes the default.
UPDATE entity SET is_default = 1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
WHERE id = (
    SELECT e.id FROM entity e JOIN brand b ON b.id = e.brand_id
    WHERE b.is_default = 1 AND e.archived = 0
    ORDER BY e.created_at, e.id
    LIMIT 1
);
