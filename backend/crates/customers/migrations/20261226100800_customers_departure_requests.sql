SET LOCAL lock_timeout = '3s';

-- What a customer who left with a broker asked the agency for (criterion 72). The agency reads that it
-- was recorded, and never the answer: it would tell whether the customer arrived or still waits.
CREATE TABLE customers.departure_requests (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    departure_id UUID NOT NULL,
    -- Without a foreign key: a restore keeps the request also when the backup does not have the customer.
    contact_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('correction', 'erasure')),
    -- Encrypted: the first name and the last initial, because the copy of the agency loses the name.
    customer_name BYTEA,
    -- What to correct, without the new value.
    note TEXT CHECK (char_length(note) BETWEEN 1 AND 500),
    recorded_by_member_id UUID NOT NULL,
    recorded_by_user_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    answer_until DATE NOT NULL,
    answer TEXT CHECK (answer IN ('done', 'contested', 'expired')),
    answered_at TIMESTAMPTZ,
    contest_reason TEXT CHECK (char_length(contest_reason) BETWEEN 1 AND 500),
    -- When the agency lost its own copy: not before the package is checked, nor in the 5 years of a closed deal.
    copy_erased_at TIMESTAMPTZ,
    told_at TIMESTAMPTZ,
    tell_attempts INTEGER NOT NULL DEFAULT 0,
    next_tell_at TIMESTAMPTZ,
    FOREIGN KEY (workspace_id, departure_id) REFERENCES customers.departures (workspace_id, id),
    CONSTRAINT departure_requests_answered_at_a_time CHECK ((answer IS NULL) = (answered_at IS NULL)),
    CONSTRAINT departure_requests_name_until_the_answer CHECK (answer IS NULL OR customer_name IS NULL),
    CONSTRAINT departure_requests_only_an_erasure_is_contested CHECK (kind = 'erasure' OR (
        copy_erased_at IS NULL AND contest_reason IS NULL AND (answer IS NULL OR answer = 'done')
    )),
    CONSTRAINT departure_requests_only_a_contest_has_a_reason CHECK (contest_reason IS NULL OR answer = 'contested')
);

CREATE UNIQUE INDEX departure_requests_erasure_once ON customers.departure_requests (departure_id, contact_id)
    WHERE kind = 'erasure';
CREATE INDEX departure_requests_contact_idx ON customers.departure_requests (workspace_id, contact_id);
CREATE INDEX departure_requests_due_idx ON customers.departure_requests (answer_until)
    WHERE kind = 'erasure' AND (answer IS NULL OR copy_erased_at IS NULL);
