SET LOCAL lock_timeout = '3s';

-- The term is of the rule the person accepted to enter the agency.
ALTER TABLE customers.departure_deals
    ADD CONSTRAINT departure_deals_hold_has_a_term CHECK (status <> 'held' OR held_until IS NOT NULL);
