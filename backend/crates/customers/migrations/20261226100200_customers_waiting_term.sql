SET LOCAL lock_timeout = '3s';

-- How long a package waits with the documents for who has no individual account. The rule is in
-- enterprise/entities/waiting_term.rs.
ALTER TABLE customers.departure_packages
    -- The notice accepted for sending, in days before the end. The next one is a smaller number.
    ADD COLUMN told_days SMALLINT CHECK (told_days > 0),
    -- The first day the notice of 7 days was refused, and the first day it was accepted.
    ADD COLUMN refused_since DATE,
    ADD COLUMN warned_on DATE,
    -- The record of what was erased: the names, without values. The broker sees it, never the agency.
    ADD COLUMN documents_erased_on DATE,
    ADD COLUMN erased_blocks TEXT[],
    ADD CONSTRAINT departure_packages_erased_documents CHECK (
        (documents_erased_on IS NULL) = (erased_blocks IS NULL)
    );

ALTER TABLE customers.arrivals ADD COLUMN documents_erased_on DATE;

-- One e-mail a day for each person, whatever the number of agencies they left.
CREATE TABLE customers.departure_wait_emails (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL,
    day DATE NOT NULL,
    attempts INTEGER NOT NULL,
    next_attempt_at TIMESTAMPTZ NOT NULL,
    sent_at TIMESTAMPTZ,
    -- The operation was told that day, so the provider was working and only this person was not reached.
    provider_worked BOOLEAN NOT NULL DEFAULT false,
    UNIQUE (user_id, day)
);
