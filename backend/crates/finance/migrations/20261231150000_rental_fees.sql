SET LOCAL lock_timeout = '3s';

-- The review of what a record of the months of a rental earned for the broker. Only ids: what it is worth now is
-- asked of the rentals, and `amount_cents` is what a person confirmed.
CREATE TABLE finance.rental_fees (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    record_id UUID NOT NULL,
    rental_id UUID NOT NULL,
    property_id UUID NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('cancelled', 'to_review', 'discarded', 'confirmed', 'issue')),
    -- Empty when the person said that the money was already in the finance.
    book_id UUID,
    amount_cents BIGINT CHECK (amount_cents BETWEEN 0 AND 99999999999),
    reviewed_at TIMESTAMPTZ,
    version INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT rental_fees_record_key UNIQUE (workspace_id, record_id),
    CONSTRAINT rental_fees_answer_rule CHECK (
        (amount_cents IS NOT NULL) = (status IN ('confirmed', 'issue'))
        AND (reviewed_at IS NOT NULL) = (status IN ('discarded', 'confirmed', 'issue'))
        AND (book_id IS NULL OR status IN ('confirmed', 'issue'))),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id)
);

CREATE INDEX rental_fees_status_idx ON finance.rental_fees (workspace_id, status);
CREATE INDEX rental_fees_rental_idx ON finance.rental_fees (workspace_id, rental_id);

ALTER TABLE finance.entries
    DROP CONSTRAINT entries_origin_check,
    ADD CONSTRAINT entries_origin_check CHECK (origin IN
        ('manual', 'statement', 'transfer', 'charge', 'loan', 'commission', 'commission_share', 'rental_fee')),
    DROP CONSTRAINT entries_origin_rule,
    ADD CONSTRAINT entries_origin_rule CHECK (
        (origin_id IS NOT NULL) = (origin IN ('charge', 'loan', 'commission', 'commission_share', 'rental_fee')));

CREATE UNIQUE INDEX entries_rental_fee_key ON finance.entries (workspace_id, origin_id)
    WHERE origin = 'rental_fee' AND deleted_at IS NULL;
