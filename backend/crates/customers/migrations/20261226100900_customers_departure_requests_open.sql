SET LOCAL lock_timeout = '3s';

CREATE INDEX departure_requests_list_idx ON customers.departure_requests (departure_id, created_at);
CREATE INDEX departure_requests_untold_idx ON customers.departure_requests (created_at) WHERE told_at IS NULL;
