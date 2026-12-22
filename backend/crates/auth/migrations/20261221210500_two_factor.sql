CREATE TABLE auth.two_factors (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL UNIQUE REFERENCES auth.users (id),
    encrypted_secret BYTEA NOT NULL,
    last_used_step BIGINT,
    created_at TIMESTAMPTZ NOT NULL,
    enabled_at TIMESTAMPTZ,
    CHECK (enabled_at IS NULL OR last_used_step IS NOT NULL)
);

CREATE TABLE auth.recovery_codes (
    id UUID PRIMARY KEY,
    two_factor_id UUID NOT NULL REFERENCES auth.two_factors (id) ON DELETE CASCADE,
    code_hash TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    used_at TIMESTAMPTZ
);

CREATE INDEX recovery_codes_two_factor_idx ON auth.recovery_codes (two_factor_id, id);
