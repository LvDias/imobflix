SET LOCAL lock_timeout = '3s';

-- What a person who left records, on the page of the departure, that a customer asked them for (criterion 73).
-- Owner and admin answer it. Nothing is erased without their yes, however long it takes.
CREATE TABLE customers.broker_requests (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    departure_id UUID NOT NULL,
    -- Without a foreign key: a restore keeps the request also when the backup does not have the customer.
    contact_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('correction', 'erasure')),
    -- Encrypted: the first name and the last initial, as the person who left knows them.
    customer_name BYTEA,
    -- What to correct, without the new value.
    note TEXT CHECK (char_length(note) BETWEEN 1 AND 500),
    created_at TIMESTAMPTZ NOT NULL,
    -- The last day owner and admin were told.
    told_on DATE NOT NULL,
    answer TEXT CHECK (answer IN ('done', 'refused')),
    answered_at TIMESTAMPTZ,
    -- Null: the customer was erased another way, and that ended it.
    answered_by_member_id UUID,
    answered_by_user_id UUID,
    refuse_reason TEXT CHECK (char_length(refuse_reason) BETWEEN 1 AND 500),
    -- Confirmed, but the package is not checked yet, or a closed deal keeps the copy of the agency.
    waits_for_copy BOOLEAN NOT NULL DEFAULT false,
    FOREIGN KEY (workspace_id, departure_id) REFERENCES customers.departures (workspace_id, id),
    CONSTRAINT broker_requests_answered_at_a_time CHECK ((answer IS NULL) = (answered_at IS NULL)),
    CONSTRAINT broker_requests_answered_by_someone CHECK (
        (answered_by_member_id IS NULL) = (answered_by_user_id IS NULL)
        AND (answer IS NOT NULL OR answered_by_member_id IS NULL)
    ),
    CONSTRAINT broker_requests_words_until_the_answer CHECK (answer IS NULL OR num_nonnulls(customer_name, note) = 0),
    CONSTRAINT broker_requests_only_an_erasure_is_refused CHECK (
        kind = 'erasure' OR (refuse_reason IS NULL AND NOT waits_for_copy AND (answer IS NULL OR answer = 'done'))
    ),
    CONSTRAINT broker_requests_only_a_refusal_has_a_reason CHECK (refuse_reason IS NULL OR answer = 'refused'),
    CONSTRAINT broker_requests_only_a_yes_erases CHECK (
        NOT waits_for_copy OR (answer = 'done' AND answered_by_user_id IS NOT NULL)
    )
);

CREATE UNIQUE INDEX broker_requests_one_open_erasure ON customers.broker_requests (departure_id, contact_id)
    WHERE kind = 'erasure' AND answer IS NULL;
CREATE INDEX broker_requests_contact_idx ON customers.broker_requests (workspace_id, contact_id);
CREATE INDEX broker_requests_open_idx ON customers.broker_requests (workspace_id, created_at) WHERE answer IS NULL;
CREATE INDEX broker_requests_copy_idx ON customers.broker_requests (id) WHERE waits_for_copy;

ALTER TABLE customers.owner_notices DROP CONSTRAINT owner_notices_kind_check;
ALTER TABLE customers.owner_notices ADD CONSTRAINT owner_notices_kind_check CHECK (kind IN (
    'contact_edited', 'contact_merged', 'contact_assigned', 'contact_exported',
    'deal_edited', 'deal_moved', 'deal_closed', 'deal_lost', 'deal_reopened',
    'request_opened', 'request_accepted', 'request_refused', 'request_cancelled',
    'erasure_requested', 'erasure_contested', 'erasure_attached', 'erasure_cancelled',
    'erasure_applied', 'erasure_fallen', 'erasure_term_ending', 'erasure_question', 'erasure_retained',
    'customer_request'
));
-- Told again, nobody did it.
ALTER TABLE customers.owner_notices DROP CONSTRAINT owner_notices_nobody_named_only_by_the_system;
ALTER TABLE customers.owner_notices ADD CONSTRAINT owner_notices_nobody_named_only_by_the_system CHECK (
    actor_member_id IS NOT NULL OR kind IN ('request_cancelled', 'erasure_applied', 'erasure_fallen',
        'erasure_term_ending', 'erasure_question', 'erasure_retained', 'customer_request')
);
