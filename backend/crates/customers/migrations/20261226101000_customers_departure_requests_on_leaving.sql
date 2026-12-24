SET LOCAL lock_timeout = '3s';

-- A request to erase that was open when the broker, or later the customer, left: what the broker takes
-- is answered here, and erasure_requests goes on only for the copy of the agency.
ALTER TABLE customers.departure_requests
    ADD COLUMN block TEXT CHECK (block IN ('document', 'rg', 'address', 'birth_date', 'marital_status', 'profession')),
    ADD COLUMN document_id UUID,
    ADD COLUMN erasure_request_id UUID,
    -- What the broker contested as a member does not count for what they take.
    ADD COLUMN contested_before BOOLEAN NOT NULL DEFAULT false,
    -- Nothing to answer while the customer is held: another term is already running for the agency.
    ADD COLUMN waits_for_hold BOOLEAN NOT NULL DEFAULT false,
    -- Null: 5 days after answer_until. Set when a hold ends, because answer_until may be long past.
    ADD COLUMN answer_at_most DATE,
    ADD CONSTRAINT departure_requests_item_of_an_erasure CHECK (
        num_nonnulls(block, document_id) = 0 OR (num_nonnulls(block, document_id) = 1 AND erasure_request_id IS NOT NULL)
    ),
    ADD CONSTRAINT departure_requests_only_an_erasure_was_open CHECK (kind = 'erasure' OR erasure_request_id IS NULL),
    DROP CONSTRAINT departure_requests_answer_check,
    -- Cancelled: the agency gave the request up, or it fell, while the customer was held.
    ADD CONSTRAINT departure_requests_answer_check CHECK (answer IN ('done', 'contested', 'expired', 'cancelled'));

DROP INDEX customers.departure_requests_erasure_once;
CREATE UNIQUE INDEX departure_requests_erasure_once ON customers.departure_requests (departure_id, contact_id)
    WHERE kind = 'erasure' AND erasure_request_id IS NULL;
CREATE UNIQUE INDEX departure_requests_one_for_each_request ON customers.departure_requests (erasure_request_id)
    WHERE erasure_request_id IS NOT NULL;

ALTER TABLE customers.erasure_requests
    -- The customer left with the broker: from here on it erases only the copy of the agency, and waits for nobody.
    ADD COLUMN departed_at TIMESTAMPTZ,
    DROP CONSTRAINT erasure_requests_applied_contested_has_the_document,
    ADD CONSTRAINT erasure_requests_applied_contested_has_the_document CHECK (
        status <> 'applied' OR contested_at IS NULL OR attached_at IS NOT NULL OR departed_at IS NOT NULL
    );
