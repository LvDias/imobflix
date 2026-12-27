-- The line of the timeline with the result. Without a foreign key: a restore copies the two in no order.
SET LOCAL lock_timeout = '3s';

ALTER TABLE customers.follow_ups ADD COLUMN result_id UUID;

CREATE INDEX follow_ups_property_idx ON customers.follow_ups (workspace_id, property_id) WHERE property_id IS NOT NULL;
