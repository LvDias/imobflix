SET LOCAL lock_timeout = '3s';

CREATE TABLE auth.terms_notices (
    user_id UUID NOT NULL REFERENCES auth.users (id),
    version TEXT NOT NULL,
    seen_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (user_id, version)
);

CREATE TABLE auth.terms_emails (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES auth.users (id),
    version TEXT NOT NULL,
    next_attempt_at TIMESTAMPTZ NOT NULL,
    sent_at TIMESTAMPTZ,
    UNIQUE (user_id, version)
);
