SET LOCAL lock_timeout = '3s';

-- The broker's own texts of contracts and authorizations. A removed one stays only to answer its action_id again, without
-- its name and text: somebody may have pasted a filled contract by mistake.
CREATE TABLE customers.contract_templates (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('contract', 'authorization')),
    text TEXT NOT NULL,
    version BIGINT NOT NULL CHECK (version > 0),
    action_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    deleted_at TIMESTAMPTZ,
    UNIQUE (workspace_id, action_id),
    CHECK (CASE WHEN deleted_at IS NULL
        THEN char_length(name) BETWEEN 1 AND 80 AND char_length(text) BETWEEN 1 AND 30000
        ELSE name = '' AND text = '' END)
);
