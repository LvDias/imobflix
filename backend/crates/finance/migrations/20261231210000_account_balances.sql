SET LOCAL lock_timeout = '3s';

CREATE TABLE finance.account_balances (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    account_id UUID NOT NULL,
    balance_on DATE NOT NULL,
    amount_cents BIGINT NOT NULL,
    version INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    CONSTRAINT account_balances_amount_rule
        CHECK (amount_cents BETWEEN -99999999999 AND 99999999999),
    UNIQUE (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id),
    FOREIGN KEY (workspace_id, book_id, account_id)
        REFERENCES finance.accounts (workspace_id, book_id, id)
);

CREATE UNIQUE INDEX account_balances_day_key ON finance.account_balances (account_id, balance_on)
    WHERE deleted_at IS NULL;

CREATE TABLE finance.account_moves (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    from_account_id UUID NOT NULL,
    to_account_id UUID NOT NULL,
    moved_on DATE NOT NULL,
    amount_cents BIGINT NOT NULL CHECK (amount_cents BETWEEN 1 AND 99999999999),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    CONSTRAINT account_moves_two_accounts CHECK (from_account_id <> to_account_id),
    UNIQUE (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id),
    FOREIGN KEY (workspace_id, book_id, from_account_id)
        REFERENCES finance.accounts (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id, to_account_id)
        REFERENCES finance.accounts (workspace_id, book_id, id)
);

CREATE INDEX account_moves_book_idx ON finance.account_moves (book_id, moved_on DESC, id DESC);

-- When the entry last changed what it takes from or brings to an account. NULL: never since it was created.
-- Before the index: a long reader stops this one at once, and not after the whole index was built.
ALTER TABLE finance.entries ADD COLUMN account_changed_at TIMESTAMPTZ;

CREATE INDEX entries_account_idx ON finance.entries (account_id, entry_date)
    WHERE account_id IS NOT NULL;
