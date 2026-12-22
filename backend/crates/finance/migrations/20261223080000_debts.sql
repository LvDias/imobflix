CREATE TABLE finance.card_debts (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    name TEXT NOT NULL,
    balance_cents BIGINT NOT NULL,
    monthly_rate NUMERIC(7, 4) NOT NULL,
    monthly_payment_cents BIGINT NOT NULL,
    card_id UUID,
    external_reference TEXT,
    version INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    CONSTRAINT card_debts_balance_rule CHECK (balance_cents BETWEEN 1 AND 99999999999),
    CONSTRAINT card_debts_rate_rule CHECK (monthly_rate BETWEEN 0 AND 100),
    CONSTRAINT card_debts_payment_rule CHECK (monthly_payment_cents BETWEEN 1 AND 99999999999),
    CONSTRAINT card_debts_reference_rule CHECK (char_length(external_reference) <= 100),
    UNIQUE (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id),
    FOREIGN KEY (workspace_id, book_id, card_id)
        REFERENCES finance.cards (workspace_id, book_id, id)
);

CREATE INDEX card_debts_book_idx ON finance.card_debts (book_id) WHERE deleted_at IS NULL;

CREATE TABLE finance.loans (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    name TEXT NOT NULL,
    installment_cents BIGINT NOT NULL,
    total_installments SMALLINT NOT NULL,
    paid_installments SMALLINT NOT NULL,
    next_due_on DATE NOT NULL,
    due_day SMALLINT NOT NULL,
    monthly_rate NUMERIC(7, 4),
    external_reference TEXT,
    version INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    CONSTRAINT loans_installment_rule CHECK (installment_cents BETWEEN 1 AND 99999999999),
    CONSTRAINT loans_count_rule CHECK (
        total_installments BETWEEN 1 AND 600
        AND paid_installments BETWEEN 0 AND total_installments),
    CONSTRAINT loans_due_day_rule CHECK (due_day BETWEEN 1 AND 31),
    CONSTRAINT loans_rate_rule CHECK (monthly_rate BETWEEN 0 AND 100),
    CONSTRAINT loans_reference_rule CHECK (char_length(external_reference) <= 100),
    UNIQUE (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id)
);

CREATE INDEX loans_book_idx ON finance.loans (book_id) WHERE deleted_at IS NULL;

CREATE TABLE finance.loan_payments (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    loan_id UUID NOT NULL,
    installment_number SMALLINT NOT NULL,
    entry_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    FOREIGN KEY (workspace_id, book_id, loan_id)
        REFERENCES finance.loans (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id, entry_id)
        REFERENCES finance.entries (workspace_id, book_id, id)
);

CREATE UNIQUE INDEX loan_payments_installment_key
    ON finance.loan_payments (loan_id, installment_number) WHERE deleted_at IS NULL;

CREATE TABLE finance.assets (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    value_cents BIGINT NOT NULL,
    valued_on DATE NOT NULL,
    note TEXT,
    external_reference TEXT,
    version INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    CONSTRAINT assets_kind_rule CHECK (kind IN ('property', 'vehicle', 'equipment', 'other')),
    CONSTRAINT assets_value_rule CHECK (value_cents BETWEEN 1 AND 99999999999),
    CONSTRAINT assets_reference_rule CHECK (char_length(external_reference) <= 100),
    UNIQUE (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id)
);

CREATE INDEX assets_book_idx ON finance.assets (book_id) WHERE deleted_at IS NULL;
