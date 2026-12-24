SET LOCAL lock_timeout = '3s';

ALTER TABLE customers.arrivals
    -- When the broker said they told the customer who has their data now.
    ADD COLUMN told_at TIMESTAMPTZ,
    ADD COLUMN reviewed_at TIMESTAMPTZ;
