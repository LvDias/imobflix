SET LOCAL lock_timeout = '3s';

-- The last day owner and admin were told that what leaves of the properties with who left has to be confirmed again.
-- Null: nothing waits for it, or nobody was told yet.
ALTER TABLE customers.departure_contacts ADD COLUMN items_told_on DATE;
