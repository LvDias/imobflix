CREATE TABLE finance.transfers (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (workspace_id, id)
);

ALTER TABLE finance.entries ADD CONSTRAINT entries_transfer_fkey
    FOREIGN KEY (workspace_id, transfer_id) REFERENCES finance.transfers (workspace_id, id);
