SET LOCAL lock_timeout = '3s';

-- The referrals that go with a broker, decided at the departure: both customers go, and nobody else wrote in it.
-- Nothing says that there was another one. It waits here until both arrive, and does not depend on the originals.
CREATE TABLE customers.departure_referrals (
    workspace_id UUID NOT NULL,
    departure_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    referrer_id UUID NOT NULL,
    -- Encrypted: the day, the note and why it is not valid.
    content BYTEA NOT NULL,
    PRIMARY KEY (departure_id, contact_id),
    FOREIGN KEY (workspace_id, departure_id) REFERENCES customers.departures (workspace_id, id)
);
CREATE INDEX departure_referrals_contact_idx ON customers.departure_referrals (workspace_id, contact_id);
CREATE INDEX departure_referrals_referrer_idx ON customers.departure_referrals (workspace_id, referrer_id);
