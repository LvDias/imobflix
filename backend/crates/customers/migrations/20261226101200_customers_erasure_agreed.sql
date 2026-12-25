SET LOCAL lock_timeout = '3s';

-- An owner or admin said yes to what the broker who left recorded about a held customer: it is erased
-- without a term and without asking them. The page of the departure never shows this.
ALTER TABLE customers.erasure_requests ADD COLUMN agreed_at TIMESTAMPTZ;
