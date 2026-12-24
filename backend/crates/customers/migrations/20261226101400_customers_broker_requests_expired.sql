SET LOCAL lock_timeout = '3s';

-- Expired: the copy of the agency was erased by its term before anybody answered.
ALTER TABLE customers.broker_requests
    DROP CONSTRAINT broker_requests_answer_check,
    ADD CONSTRAINT broker_requests_answer_check CHECK (answer IN ('done', 'refused', 'expired')),
    DROP CONSTRAINT broker_requests_only_an_erasure_is_refused,
    ADD CONSTRAINT broker_requests_only_an_erasure_is_refused CHECK (
        kind = 'erasure'
        OR (refuse_reason IS NULL AND NOT waits_for_copy AND (answer IS NULL OR answer IN ('done', 'expired')))
    );
