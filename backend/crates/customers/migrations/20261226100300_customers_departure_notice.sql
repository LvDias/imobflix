SET LOCAL lock_timeout = '3s';

-- The e-mail that says customers wait for who left. Who leaves the agency after told_at, because
-- they were held, is told again.
ALTER TABLE customers.departures
    ADD COLUMN told_at TIMESTAMPTZ,
    ADD COLUMN tell_attempts INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN next_tell_at TIMESTAMPTZ;
