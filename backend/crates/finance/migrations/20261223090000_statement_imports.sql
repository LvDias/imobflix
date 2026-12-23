CREATE TABLE finance.statement_imports (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    account_id UUID NOT NULL,
    user_id UUID NOT NULL,
    format TEXT NOT NULL CHECK (format IN ('ofx', 'csv')),
    lines JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL,
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id),
    FOREIGN KEY (workspace_id, book_id, account_id)
        REFERENCES finance.accounts (workspace_id, book_id, id)
);

CREATE INDEX statement_imports_user_idx
    ON finance.statement_imports (workspace_id, user_id, expires_at);
CREATE INDEX statement_imports_expiry_idx ON finance.statement_imports (expires_at);

CREATE TABLE finance.imported_lines (
    entry_id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    account_id UUID NOT NULL,
    bank_id TEXT NOT NULL CHECK (char_length(bank_id) BETWEEN 1 AND 255),
    posted_on DATE NOT NULL,
    signed_cents BIGINT NOT NULL CHECK (signed_cents <> 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (workspace_id, book_id, entry_id)
        REFERENCES finance.entries (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id, account_id)
        REFERENCES finance.accounts (workspace_id, book_id, id)
);

CREATE INDEX imported_lines_bank_idx ON finance.imported_lines (account_id, bank_id);
