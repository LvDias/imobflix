SET LOCAL lock_timeout = '3s';

CREATE TABLE finance.confirmed_imports (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    account_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    undone_at TIMESTAMPTZ,
    UNIQUE (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id),
    FOREIGN KEY (workspace_id, book_id, account_id)
        REFERENCES finance.accounts (workspace_id, book_id, id)
);

CREATE INDEX confirmed_imports_book_idx
    ON finance.confirmed_imports (book_id, created_at DESC, id DESC);

-- previous_*: only of an entry that the import settled. line_*: the line of an earlier import that it came from.
CREATE TABLE finance.confirmed_import_entries (
    import_id UUID NOT NULL,
    entry_id UUID NOT NULL,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    entry_version INTEGER NOT NULL,
    commission_version INTEGER,
    previous_on DATE,
    previous_account_id UUID,
    previous_amount_cents BIGINT,
    line_account_id UUID,
    line_bank_id TEXT,
    line_posted_on DATE,
    line_signed_cents BIGINT,
    PRIMARY KEY (import_id, entry_id),
    CONSTRAINT confirmed_import_entries_previous_rule CHECK (
        (previous_on IS NULL) = (previous_amount_cents IS NULL)
        AND (previous_account_id IS NULL OR previous_on IS NOT NULL)
    ),
    CONSTRAINT confirmed_import_entries_line_rule
        CHECK (num_nonnulls(line_account_id, line_bank_id, line_posted_on, line_signed_cents) IN (0, 4)),
    FOREIGN KEY (workspace_id, book_id, import_id)
        REFERENCES finance.confirmed_imports (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id, entry_id)
        REFERENCES finance.entries (workspace_id, book_id, id)
);

CREATE INDEX confirmed_import_entries_entry_idx ON finance.confirmed_import_entries (entry_id);
