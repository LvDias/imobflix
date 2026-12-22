CREATE TABLE auth.sessions (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES auth.users (id),
    device TEXT,
    mobile BOOLEAN NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    last_used_at TIMESTAMPTZ NOT NULL,
    ended_at TIMESTAMPTZ
);

CREATE INDEX sessions_user_idx ON auth.sessions (user_id, last_used_at DESC, id) WHERE ended_at IS NULL;

CREATE TABLE auth.refresh_tokens (
    token_hash TEXT PRIMARY KEY,
    session_id UUID NOT NULL REFERENCES auth.sessions (id),
    created_at TIMESTAMPTZ NOT NULL,
    replaced_at TIMESTAMPTZ
);

CREATE UNIQUE INDEX refresh_tokens_current_key ON auth.refresh_tokens (session_id)
    WHERE replaced_at IS NULL;
