CREATE TABLE finance.invoice_payments (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    card_id UUID NOT NULL,
    closing_on DATE NOT NULL,
    paid_on DATE NOT NULL,
    account_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    UNIQUE (workspace_id, book_id, card_id, id),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id),
    FOREIGN KEY (workspace_id, book_id, card_id)
        REFERENCES finance.cards (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id, account_id)
        REFERENCES finance.accounts (workspace_id, book_id, id)
);

CREATE INDEX invoice_payments_card_idx ON finance.invoice_payments (card_id, closing_on)
    WHERE deleted_at IS NULL;

ALTER TABLE finance.entries ADD CONSTRAINT entries_invoice_payment_fkey
    FOREIGN KEY (workspace_id, book_id, card_id, invoice_payment_id)
    REFERENCES finance.invoice_payments (workspace_id, book_id, card_id, id);

CREATE INDEX entries_invoice_payment_idx ON finance.entries (invoice_payment_id)
    WHERE invoice_payment_id IS NOT NULL;
CREATE INDEX entries_card_idx ON finance.entries (card_id, entry_date)
    WHERE card_id IS NOT NULL AND deleted_at IS NULL;

CREATE TABLE finance.invoice_moves (
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    entry_id UUID PRIMARY KEY,
    card_id UUID NOT NULL,
    entry_date DATE NOT NULL,
    billed_on DATE NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (workspace_id, book_id, entry_id)
        REFERENCES finance.entries (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id, card_id)
        REFERENCES finance.cards (workspace_id, book_id, id)
);
