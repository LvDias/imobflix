CREATE TABLE auth.invitations (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL REFERENCES auth.workspaces (id),
    email TEXT NOT NULL,
    email_normalized TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('admin', 'broker', 'finance', 'assistant')),
    token_hash TEXT NOT NULL,
    invited_by UUID NOT NULL REFERENCES auth.users (id),
    expires_at TIMESTAMPTZ NOT NULL,
    accepted_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    deleted_at TIMESTAMPTZ
);

CREATE UNIQUE INDEX invitations_pending_email_key ON auth.invitations (workspace_id, email_normalized)
    WHERE accepted_at IS NULL AND deleted_at IS NULL;
CREATE INDEX invitations_workspace_idx ON auth.invitations (workspace_id, id);
