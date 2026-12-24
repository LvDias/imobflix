SET LOCAL lock_timeout = '3s';

ALTER TABLE customers.deals ADD COLUMN property_id UUID;

CREATE INDEX deals_property_idx ON customers.deals (workspace_id, property_id) WHERE property_id IS NOT NULL;
