SET LOCAL lock_timeout = '3s';

-- A person who asked to leave Imobflix, written only by docs/ops/erase-account.sql. The API has no permission here.
-- Only ids and dates, and no foreign key: the row outlives the account.
CREATE TABLE auth.account_closures (
    id UUID PRIMARY KEY,
    -- Null for who only takes part in accounts of others.
    workspace_id UUID,
    user_id UUID NOT NULL,
    asked_at TIMESTAMPTZ NOT NULL,
    erase_from TIMESTAMPTZ NOT NULL,
    withdrawn_at TIMESTAMPTZ,
    erased_at TIMESTAMPTZ,
    -- What was turned off, to give back exactly that.
    member_ids UUID[] NOT NULL,
    form_ids UUID[] NOT NULL,
    CHECK (withdrawn_at IS NULL OR erased_at IS NULL)
);

CREATE UNIQUE INDEX account_closures_open_key ON auth.account_closures (user_id) WHERE withdrawn_at IS NULL;
