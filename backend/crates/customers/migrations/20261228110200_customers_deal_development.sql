SET LOCAL lock_timeout = '3s';

-- A deal is of a property or of a development, never of both.
ALTER TABLE customers.deals
    ADD COLUMN development_id UUID,
    ADD COLUMN floor_plan_id UUID,
    ADD CONSTRAINT deals_one_link CHECK (num_nonnulls(property_id, development_id) <= 1),
    ADD CONSTRAINT deals_floor_plan_link CHECK (floor_plan_id IS NULL OR development_id IS NOT NULL);

CREATE INDEX deals_development_idx ON customers.deals (workspace_id, development_id) WHERE development_id IS NOT NULL;
