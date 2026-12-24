SET LOCAL lock_timeout = '3s';

-- A correction asked for again joins the open one, so its text may hold more than one.
ALTER TABLE customers.departure_requests
    DROP CONSTRAINT departure_requests_note_check,
    ADD CONSTRAINT departure_requests_note_check CHECK (char_length(note) BETWEEN 1 AND 2000);

CREATE UNIQUE INDEX departure_requests_correction_open_once ON customers.departure_requests (departure_id, contact_id)
    WHERE kind = 'correction' AND answer IS NULL;
CREATE INDEX departure_requests_list_idx ON customers.departure_requests (departure_id, created_at);
CREATE INDEX departure_requests_untold_idx ON customers.departure_requests (created_at) WHERE told_at IS NULL;
