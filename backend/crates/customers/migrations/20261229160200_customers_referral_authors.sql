SET LOCAL lock_timeout = '3s';

-- Whether somebody other than who recorded it wrote in it, also when who recorded it writes again later. What
-- somebody else of the agency wrote never leaves with a broker.
ALTER TABLE customers.referrals ADD COLUMN has_other_author BOOLEAN NOT NULL DEFAULT false;
