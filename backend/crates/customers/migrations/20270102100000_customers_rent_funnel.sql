SET LOCAL lock_timeout = '3s';

-- Every stage of before, and every one that the previous image or an older backup writes, is of the sale funnel.
ALTER TABLE customers.stages ADD COLUMN funnel TEXT NOT NULL DEFAULT 'sale'
    CONSTRAINT stages_known_funnel CHECK (funnel IN ('sale', 'rent'));

DROP INDEX customers.stages_name_unique;
DROP INDEX customers.stages_kind_unique;
CREATE UNIQUE INDEX stages_name_unique ON customers.stages (workspace_id, funnel, name_key) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX stages_kind_unique ON customers.stages (workspace_id, funnel, kind) WHERE kind <> 'open' AND deleted_at IS NULL;
