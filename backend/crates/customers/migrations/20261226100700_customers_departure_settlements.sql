SET LOCAL lock_timeout = '3s';

-- The deals of a departure that take a commission or a contest. It stands alone, without a key to
-- the deal: it is what both sides still read after the deal left the agency.
CREATE TABLE customers.departure_settlements (
    workspace_id UUID NOT NULL,
    departure_id UUID NOT NULL REFERENCES customers.departures (id),
    deal_id UUID NOT NULL,
    property_title TEXT,
    -- By who left. When false, the page of that person never shows the property.
    was_seen BOOLEAN NOT NULL,
    -- In progress, or held, at the departure.
    takes_commission BOOLEAN NOT NULL,
    -- Someone else had ended what would hold it, in the 30 days before.
    contestable_as TEXT CHECK (contestable_as IN ('lost', 'left_documentation')),
    contestable_on DATE,
    PRIMARY KEY (departure_id, deal_id),
    CONSTRAINT departure_settlements_contestable_with_a_day CHECK ((contestable_as IS NULL) = (contestable_on IS NULL)),
    CONSTRAINT departure_settlements_has_a_use CHECK (takes_commission OR contestable_as IS NOT NULL)
);

-- Every commission the agency recorded, with its answer. The newest one counts.
CREATE TABLE customers.departure_commissions (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    departure_id UUID NOT NULL,
    deal_id UUID NOT NULL,
    amount_cents BIGINT CHECK (amount_cents > 0),
    percentage NUMERIC(7, 4) CHECK (percentage > 0 AND percentage <= 100),
    recorded_at TIMESTAMPTZ NOT NULL,
    recorded_by_member_id UUID NOT NULL,
    answer TEXT CHECK (answer IN ('accepted', 'disagreed')),
    answered_at TIMESTAMPTZ,
    FOREIGN KEY (departure_id, deal_id) REFERENCES customers.departure_settlements (departure_id, deal_id),
    CONSTRAINT departure_commissions_one_typed CHECK (num_nonnulls(amount_cents, percentage) = 1),
    CONSTRAINT departure_commissions_answered_at_a_time CHECK ((answer IS NULL) = (answered_at IS NULL))
);

CREATE INDEX departure_commissions_deal_idx ON customers.departure_commissions (departure_id, deal_id, recorded_at);
CREATE UNIQUE INDEX departure_commissions_accepted_once
    ON customers.departure_commissions (departure_id, deal_id) WHERE answer = 'accepted';

-- Once per deal: of the hold, while it runs, or of a deal ended before the departure, with the
-- commission the person asks.
CREATE TABLE customers.departure_contests (
    workspace_id UUID NOT NULL,
    departure_id UUID NOT NULL,
    deal_id UUID NOT NULL,
    -- Erased with the data of a customer of the deal.
    reason TEXT CHECK (char_length(reason) BETWEEN 1 AND 500),
    amount_cents BIGINT CHECK (amount_cents > 0),
    percentage NUMERIC(7, 4) CHECK (percentage > 0 AND percentage <= 100),
    contested_at TIMESTAMPTZ NOT NULL,
    answer TEXT CHECK (answer IN ('kept', 'accepted', 'refused')),
    answered_at TIMESTAMPTZ,
    answered_by_member_id UUID,
    PRIMARY KEY (departure_id, deal_id),
    FOREIGN KEY (departure_id, deal_id) REFERENCES customers.departure_settlements (departure_id, deal_id),
    CONSTRAINT departure_contests_one_typed CHECK (num_nonnulls(amount_cents, percentage) <= 1),
    CONSTRAINT departure_contests_answered_whole CHECK (num_nonnulls(answer, answered_at, answered_by_member_id) IN (0, 3)),
    CONSTRAINT departure_contests_answer_of_its_kind
        CHECK (answer IS NULL OR (answer = 'kept') = (num_nonnulls(amount_cents, percentage) = 0))
);

CREATE INDEX departures_workspace_idx ON customers.departures (workspace_id, left_at);
