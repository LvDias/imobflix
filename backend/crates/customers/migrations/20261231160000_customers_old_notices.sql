SET LOCAL lock_timeout = '3s';

-- What `erase_old` looks for in every account, every 6 hours.
CREATE INDEX owner_notices_old_values_idx ON customers.owner_notices (occurred_at) WHERE previous_value IS NOT NULL;
CREATE INDEX owner_notices_seen_idx ON customers.owner_notices (seen_at) WHERE seen_at IS NOT NULL;
