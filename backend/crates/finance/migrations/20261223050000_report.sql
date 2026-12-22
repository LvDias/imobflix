CREATE TABLE finance.opening_balances (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    year SMALLINT NOT NULL,
    amount_cents BIGINT NOT NULL,
    version INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    CONSTRAINT opening_balances_year_rule CHECK (year BETWEEN 1900 AND 2199),
    CONSTRAINT opening_balances_amount_rule
        CHECK (amount_cents BETWEEN -99999999999 AND 99999999999),
    UNIQUE (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id)
);

CREATE UNIQUE INDEX opening_balances_year_key ON finance.opening_balances (book_id, year)
    WHERE deleted_at IS NULL;
