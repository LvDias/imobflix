CREATE TABLE auth.password_recoveries (
    user_id UUID PRIMARY KEY REFERENCES auth.users (id),
    email_normalized TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL
);
