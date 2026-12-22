CREATE TABLE finance.recurring_charges (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    name TEXT NOT NULL,
    payment_method TEXT NOT NULL CHECK (payment_method IN
        ('pix', 'boleto', 'transfer', 'credit_card', 'debit_card', 'cash', 'other')),
    card_id UUID,
    amount_cents BIGINT NOT NULL CHECK (amount_cents BETWEEN 1 AND 99999999999),
    frequency TEXT NOT NULL CHECK (frequency IN ('monthly', 'yearly')),
    due_month SMALLINT CHECK (due_month BETWEEN 1 AND 12),
    due_day SMALLINT NOT NULL CHECK (due_day BETWEEN 1 AND 31),
    notice_day SMALLINT NOT NULL CHECK (notice_day BETWEEN 1 AND 31),
    category_id UUID NOT NULL,
    entry_group TEXT NOT NULL DEFAULT 'expense' CHECK (entry_group = 'expense'),
    subcategory_id UUID,
    responsible_id UUID NOT NULL,
    is_active BOOLEAN NOT NULL,
    notify BOOLEAN NOT NULL,
    starts_on DATE NOT NULL,
    paid_until DATE,
    ended_on DATE,
    external_reference TEXT CHECK (char_length(external_reference) <= 100),
    version INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT recurring_charges_card_rule CHECK (
        (card_id IS NOT NULL) = (payment_method = 'credit_card')),
    CONSTRAINT recurring_charges_month_rule CHECK (
        (due_month IS NOT NULL) = (frequency = 'yearly')),
    UNIQUE (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id),
    CONSTRAINT recurring_charges_category_fkey
        FOREIGN KEY (workspace_id, book_id, category_id, entry_group)
        REFERENCES finance.categories (workspace_id, book_id, id, entry_group),
    FOREIGN KEY (workspace_id, book_id, subcategory_id)
        REFERENCES finance.subcategories (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id, card_id)
        REFERENCES finance.cards (workspace_id, book_id, id)
);

CREATE INDEX recurring_charges_book_idx ON finance.recurring_charges (workspace_id, book_id);
CREATE INDEX recurring_charges_category_idx ON finance.recurring_charges (category_id);

CREATE TABLE finance.charge_payments (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    charge_id UUID NOT NULL,
    due_date DATE NOT NULL,
    previous_paid_until DATE,
    entry_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    FOREIGN KEY (workspace_id, book_id, charge_id)
        REFERENCES finance.recurring_charges (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id, entry_id)
        REFERENCES finance.entries (workspace_id, book_id, id)
);

CREATE UNIQUE INDEX charge_payments_cycle_key ON finance.charge_payments (charge_id, due_date)
    WHERE deleted_at IS NULL;

CREATE TABLE finance.charge_emails (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    user_id UUID NOT NULL,
    day DATE NOT NULL,
    attempts INTEGER NOT NULL,
    next_attempt_at TIMESTAMPTZ NOT NULL,
    sent_at TIMESTAMPTZ,
    UNIQUE (workspace_id, user_id, day)
);
