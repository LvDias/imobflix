SET LOCAL lock_timeout = '3s';

-- Whether somebody other than who recorded it wrote in it, also when who recorded it writes again later. What
-- somebody else of the agency wrote never leaves with a broker.
ALTER TABLE customers.referrals ADD COLUMN has_other_author BOOLEAN NOT NULL DEFAULT false;
-- Nobody knows who wrote in the ones from before: each change goes up in `version`, and any of them counts.
UPDATE customers.referrals SET has_other_author = true WHERE version > 1;
