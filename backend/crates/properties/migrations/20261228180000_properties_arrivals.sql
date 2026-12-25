SET LOCAL lock_timeout = '3s';

-- What the page of the arrival says, until the person marks it as seen.
ALTER TABLE properties.arrivals
    ADD COLUMN authorization_state TEXT CHECK (authorization_state IN ('ended_with_departure', 'given_to_captor')),
    ADD COLUMN has_rental_without_party BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN reviewed_at TIMESTAMPTZ;

-- An account that only receives has a counter before its first property.
ALTER TABLE properties.code_counters
    DROP CONSTRAINT code_counters_last_number_check,
    ADD CONSTRAINT code_counters_last_number_check CHECK (last_number >= 0);

CREATE INDEX arrivals_pending_idx ON properties.arrivals (workspace_id) WHERE reviewed_at IS NULL;

ALTER TABLE properties.history
    DROP CONSTRAINT history_kind_check,
    ADD CONSTRAINT history_kind_check CHECK (
        kind IN ('registered', 'updated', 'status_changed', 'removed', 'restored', 'arrived'));
