CREATE TABLE finance.budgets (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    category_id UUID NOT NULL,
    entry_group TEXT NOT NULL DEFAULT 'expense',
    external_reference TEXT,
    version INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT budgets_group_rule CHECK (entry_group = 'expense'),
    CONSTRAINT budgets_external_reference_rule CHECK (char_length(external_reference) <= 100),
    CONSTRAINT budgets_category_key UNIQUE (category_id),
    UNIQUE (workspace_id, book_id, id),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id),
    CONSTRAINT budgets_category_fkey FOREIGN KEY (workspace_id, book_id, category_id, entry_group)
        REFERENCES finance.categories (workspace_id, book_id, id, entry_group)
);

CREATE INDEX budgets_book_idx ON finance.budgets (workspace_id, book_id);

CREATE TABLE finance.budget_amounts (
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    budget_id UUID NOT NULL,
    starts_on DATE NOT NULL,
    amount_cents BIGINT,
    PRIMARY KEY (budget_id, starts_on),
    CONSTRAINT budget_amounts_start_rule CHECK (extract(day FROM starts_on) = 1),
    CONSTRAINT budget_amounts_amount_rule CHECK (amount_cents BETWEEN 1 AND 99999999999),
    FOREIGN KEY (workspace_id, book_id, budget_id)
        REFERENCES finance.budgets (workspace_id, book_id, id)
);

CREATE TABLE finance.reserve_goals (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    book_id UUID NOT NULL,
    months SMALLINT NOT NULL,
    version INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT reserve_goals_months_rule CHECK (months BETWEEN 1 AND 60),
    CONSTRAINT reserve_goals_book_key UNIQUE (book_id),
    FOREIGN KEY (workspace_id, book_id) REFERENCES finance.books (workspace_id, id)
);
