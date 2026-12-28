SET LOCAL lock_timeout = '3s';

-- The part of each landlord in the transfers of the months. All of a rental have one, and make 100, or none counts:
-- with somebody missing or another sum, the rental is read as without them. Empty in who is not a landlord.
ALTER TABLE properties.rental_parties
    ADD COLUMN share NUMERIC(7, 4) CHECK (share BETWEEN 0 AND 100),
    ADD CONSTRAINT rental_parties_share_role_check CHECK (share IS NULL OR role = 'landlord');

-- When somebody last changed them: a month with a transfer from before it proposes nothing.
ALTER TABLE properties.rentals ADD COLUMN shares_set_at TIMESTAMPTZ;
