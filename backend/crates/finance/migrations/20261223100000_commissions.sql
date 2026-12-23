CREATE TABLE finance.commissions (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    deal_id UUID NOT NULL,
    closing_id UUID NOT NULL,
    closed_on DATE,
    sale_value_cents BIGINT CHECK (sale_value_cents > 0),
    fee_cents BIGINT CHECK (fee_cents > 0),
    fee_percentage NUMERIC(7, 4) CHECK (fee_percentage BETWEEN 0 AND 100),
    status TEXT NOT NULL CHECK (status IN
        ('to_review', 'discarded', 'confirmed', 'issue', 'resolved', 'reopened')),
    book_id UUID,
    amount_cents BIGINT CHECK (amount_cents BETWEEN 1 AND 99999999999),
    issue_reason TEXT CHECK (issue_reason IN ('received', 'transfer')),
    reviewed_at TIMESTAMPTZ,
    reopened_at TIMESTAMPTZ,
    resolved_at TIMESTAMPTZ,
    version INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT commissions_closing_key UNIQUE (workspace_id, closing_id),
    CONSTRAINT commissions_closing_rule CHECK (
        CASE num_nonnulls(closed_on, sale_value_cents, fee_cents, fee_percentage)
            WHEN 4 THEN TRUE
            WHEN 0 THEN status = 'reopened' AND book_id IS NULL
            ELSE FALSE
        END),
    CONSTRAINT commissions_book_rule CHECK (
        (book_id IS NULL) = (amount_cents IS NULL)
        AND CASE
            WHEN status IN ('confirmed', 'issue', 'resolved') THEN book_id IS NOT NULL
            WHEN status IN ('to_review', 'discarded') THEN book_id IS NULL
            ELSE TRUE
        END),
    CONSTRAINT commissions_dates_rule CHECK (
        (reopened_at IS NOT NULL) = (status IN ('issue', 'resolved', 'reopened'))
        AND (issue_reason IS NOT NULL) = (status IN ('issue', 'resolved'))
        AND (resolved_at IS NOT NULL) = (status = 'resolved')
        AND (status = 'reopened' OR (reviewed_at IS NULL) = (status = 'to_review'))),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id)
);

CREATE INDEX commissions_status_idx ON finance.commissions (workspace_id, status);
CREATE INDEX commissions_deal_idx ON finance.commissions (workspace_id, deal_id)
    WHERE status = 'issue';

CREATE INDEX entries_commission_idx ON finance.entries (origin_id) WHERE origin = 'commission';
