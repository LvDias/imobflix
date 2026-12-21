CREATE SCHEMA IF NOT EXISTS auth;

CREATE TABLE auth.users (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    email TEXT NOT NULL,
    email_normalized TEXT NOT NULL,
    phone TEXT NOT NULL,
    password_hash TEXT NOT NULL,
    email_verified_at TIMESTAMPTZ,
    phone_verified_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    deleted_at TIMESTAMPTZ
);

CREATE UNIQUE INDEX users_verified_email_key ON auth.users (email_normalized)
    WHERE email_verified_at IS NOT NULL AND deleted_at IS NULL;
CREATE UNIQUE INDEX users_verified_phone_key ON auth.users (phone)
    WHERE phone_verified_at IS NOT NULL AND deleted_at IS NULL;

CREATE TABLE auth.workspaces (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    holder_document_type TEXT NOT NULL CHECK (holder_document_type IN ('cpf', 'cnpj')),
    holder_document TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    deleted_at TIMESTAMPTZ
);

CREATE UNIQUE INDEX workspaces_holder_document_key ON auth.workspaces (holder_document)
    WHERE deleted_at IS NULL;

CREATE TABLE auth.members (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL REFERENCES auth.workspaces (id),
    user_id UUID NOT NULL REFERENCES auth.users (id),
    role TEXT NOT NULL CHECK (role IN ('owner', 'admin', 'broker', 'finance', 'assistant')),
    finance_granted BOOLEAN NOT NULL DEFAULT false
        CHECK (NOT finance_granted OR role IN ('admin', 'broker')),
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    deleted_at TIMESTAMPTZ
);

CREATE UNIQUE INDEX members_user_key ON auth.members (user_id) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX members_owner_key ON auth.members (workspace_id)
    WHERE role = 'owner' AND deleted_at IS NULL;
CREATE INDEX members_workspace_idx ON auth.members (workspace_id, id);

CREATE TABLE auth.rate_limits (
    scope TEXT NOT NULL,
    subject_hash TEXT NOT NULL,
    hits TIMESTAMPTZ[] NOT NULL,
    PRIMARY KEY (scope, subject_hash)
);
