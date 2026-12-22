CREATE TABLE auth.notices (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES auth.users (id),
    kind TEXT NOT NULL CHECK (kind IN (
        'password_changed', 'email_changed', 'phone_changed',
        'two_factor_enabled', 'two_factor_disabled', 'second_step_blocked'
    )),
    recipient TEXT NOT NULL,
    occurred_at TIMESTAMPTZ NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    next_attempt_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX notices_due_idx ON auth.notices (next_attempt_at, id);

CREATE INDEX refresh_tokens_session_idx ON auth.refresh_tokens (session_id);
