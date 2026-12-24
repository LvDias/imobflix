SET LOCAL lock_timeout = '3s';

-- How a hold ended. The deal then left with its customer, stayed closed, or stayed because it is of
-- the agency.
ALTER TABLE customers.departure_deals
    -- Decided at the departure: whoever is the main customer later changes nothing.
    ADD COLUMN follows_the_broker BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN ended_as TEXT CHECK (ended_as IN ('closed', 'lost', 'released', 'expired')),
    ADD COLUMN ended_at TIMESTAMPTZ,
    DROP CONSTRAINT departure_deals_status_check,
    DROP CONSTRAINT departure_deals_hold_has_a_reason,
    DROP CONSTRAINT departure_deals_only_a_hold_ends,
    ADD CONSTRAINT departure_deals_status_check CHECK (status IN ('left', 'held', 'closed', 'stayed')),
    ADD CONSTRAINT departure_deals_hold_has_a_reason
        CHECK ((status = 'held' OR ended_as IS NOT NULL) = (held_by_proposal OR held_by_documentation)),
    ADD CONSTRAINT departure_deals_only_a_hold_ends
        CHECK (status = 'held' OR ended_as IS NOT NULL OR held_until IS NULL),
    ADD CONSTRAINT departure_deals_an_ended_hold_is_not_held
        CHECK ((ended_as IS NULL) = (ended_at IS NULL) AND (status <> 'held' OR ended_as IS NULL)),
    ADD CONSTRAINT departure_deals_only_a_hold_stays CHECK (status <> 'stayed' OR ended_as IS NOT NULL);

CREATE INDEX departure_deals_term_idx ON customers.departure_deals (held_until) WHERE status = 'held';
