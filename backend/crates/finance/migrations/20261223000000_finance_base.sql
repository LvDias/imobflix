CREATE SCHEMA IF NOT EXISTS finance;

CREATE TABLE finance.books (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('business', 'personal')),
    version INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    UNIQUE (workspace_id, id)
);

CREATE TABLE finance.book_access (
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    member_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (book_id, member_id),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id)
);

CREATE INDEX book_access_member_idx ON finance.book_access (workspace_id, member_id);

CREATE TABLE finance.categories (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    name TEXT NOT NULL,
    entry_group TEXT NOT NULL
        CHECK (entry_group IN
            ('income', 'expense', 'investment', 'redemption', 'contribution', 'withdrawal')),
    risk TEXT CHECK (risk IN ('high', 'medium', 'low')),
    external_reference TEXT CHECK (char_length(external_reference) <= 100),
    version INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    CHECK ((risk IS NOT NULL) = (entry_group IN ('investment', 'redemption'))),
    UNIQUE (workspace_id, book_id, id),
    UNIQUE (workspace_id, book_id, id, entry_group),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id)
);

CREATE UNIQUE INDEX categories_name_key ON finance.categories (book_id, lower(name))
    WHERE deleted_at IS NULL;

CREATE TABLE finance.subcategories (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    category_id UUID,
    name TEXT NOT NULL,
    version INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    UNIQUE (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id),
    FOREIGN KEY (workspace_id, book_id, category_id)
        REFERENCES finance.categories (workspace_id, book_id, id)
);

CREATE UNIQUE INDEX subcategories_name_key
    ON finance.subcategories (book_id, category_id, lower(name)) NULLS NOT DISTINCT
    WHERE deleted_at IS NULL;

CREATE TABLE finance.accounts (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    name TEXT NOT NULL,
    bank TEXT,
    last_digits TEXT CHECK (last_digits ~ '^[0-9]{4}$'),
    version INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    UNIQUE (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id)
);

CREATE UNIQUE INDEX accounts_name_key ON finance.accounts (book_id, lower(name))
    WHERE deleted_at IS NULL;

CREATE TABLE finance.cards (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    name TEXT NOT NULL,
    limit_cents BIGINT NOT NULL CHECK (limit_cents BETWEEN 1 AND 99999999999),
    closing_day SMALLINT NOT NULL CHECK (closing_day BETWEEN 1 AND 31),
    due_day SMALLINT NOT NULL CHECK (due_day BETWEEN 1 AND 31),
    last_digits TEXT CHECK (last_digits ~ '^[0-9]{4}$'),
    external_reference TEXT CHECK (char_length(external_reference) <= 100),
    version INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    UNIQUE (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id)
);

CREATE UNIQUE INDEX cards_name_key ON finance.cards (book_id, lower(name))
    WHERE deleted_at IS NULL;

CREATE TABLE finance.card_previous_days (
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    card_id UUID NOT NULL,
    valid_until DATE NOT NULL,
    closing_day SMALLINT NOT NULL CHECK (closing_day BETWEEN 1 AND 31),
    due_day SMALLINT NOT NULL CHECK (due_day BETWEEN 1 AND 31),
    PRIMARY KEY (card_id, valid_until),
    FOREIGN KEY (workspace_id, book_id, card_id)
        REFERENCES finance.cards (workspace_id, book_id, id)
);

CREATE TABLE finance.entries (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    entry_date DATE NOT NULL,
    description TEXT NOT NULL,
    category_id UUID NOT NULL,
    entry_group TEXT NOT NULL,
    subcategory_id UUID,
    payment_method TEXT NOT NULL CHECK (payment_method IN
        ('pix', 'boleto', 'transfer', 'credit_card', 'debit_card', 'cash', 'other')),
    account_id UUID,
    card_id UUID,
    amount_cents BIGINT NOT NULL CHECK (amount_cents BETWEEN 1 AND 99999999999),
    status TEXT NOT NULL CHECK (status IN ('settled', 'pending', 'cancelled')),
    frequency TEXT NOT NULL CHECK (frequency IN ('once', 'monthly', 'yearly')),
    note TEXT,
    external_reference TEXT CHECK (char_length(external_reference) <= 100),
    origin TEXT NOT NULL CHECK (origin IN
        ('manual', 'statement', 'transfer', 'charge', 'loan', 'commission')),
    origin_id UUID,
    transfer_id UUID,
    invoice_payment_id UUID,
    installment_series_id UUID,
    installment_number SMALLINT,
    installment_count SMALLINT,
    version INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    CONSTRAINT entries_card_rule CHECK (
        (card_id IS NOT NULL) = (payment_method = 'credit_card')
        AND (card_id IS NULL OR (entry_group = 'expense' AND account_id IS NULL))),
    CONSTRAINT entries_invoice_payment_rule CHECK (
        (invoice_payment_id IS NOT NULL) = (card_id IS NOT NULL AND status = 'settled')),
    CONSTRAINT entries_origin_rule CHECK (
        (origin_id IS NOT NULL) = (origin IN ('charge', 'loan', 'commission'))),
    CONSTRAINT entries_installment_rule CHECK (
        num_nonnulls(installment_series_id, installment_number, installment_count) IN (0, 3)
        AND installment_number BETWEEN 1 AND installment_count),
    UNIQUE (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id),
    CONSTRAINT entries_category_fkey FOREIGN KEY (workspace_id, book_id, category_id, entry_group)
        REFERENCES finance.categories (workspace_id, book_id, id, entry_group),
    FOREIGN KEY (workspace_id, book_id, subcategory_id)
        REFERENCES finance.subcategories (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id, account_id)
        REFERENCES finance.accounts (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id, card_id)
        REFERENCES finance.cards (workspace_id, book_id, id)
);

CREATE INDEX entries_book_date_idx ON finance.entries (book_id, entry_date DESC, id DESC)
    WHERE deleted_at IS NULL;
CREATE INDEX entries_category_idx ON finance.entries (category_id);

CREATE TABLE finance.actions (
    workspace_id UUID NOT NULL,
    user_id UUID NOT NULL,
    operation TEXT NOT NULL,
    id UUID NOT NULL,
    record_ids UUID[] NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (workspace_id, user_id, operation, id)
);
