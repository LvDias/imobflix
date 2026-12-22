ALTER TABLE auth.users
    ADD COLUMN terms_version TEXT,
    ADD COLUMN terms_accepted_at TIMESTAMPTZ,
    ADD COLUMN marketing_consent_version TEXT,
    ADD COLUMN marketing_consented_at TIMESTAMPTZ,
    ADD COLUMN marketing_revoked_at TIMESTAMPTZ;

CREATE TABLE auth.verification_codes (
    user_id UUID NOT NULL REFERENCES auth.users (id),
    channel TEXT NOT NULL CHECK (channel IN ('email', 'phone')),
    id UUID NOT NULL UNIQUE,
    code_hash TEXT NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    expires_at TIMESTAMPTZ,
    consumed_at TIMESTAMPTZ,
    resend_at TIMESTAMPTZ,
    resend_block TEXT CHECK (resend_block IN ('daily_limit_reached', 'sending_unavailable')),
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (user_id, channel)
);
