CREATE TABLE auth.person_events (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES auth.users (id),
    event TEXT NOT NULL CHECK (event IN (
        'session_started', 'session_ended', 'all_sessions_ended', 'session_ended_token_reused',
        'password_changed', 'password_recovered',
        'two_factor_enabled', 'two_factor_disabled', 'recovery_code_used',
        'email_changed', 'phone_changed',
        'profile_changed', 'bank_details_changed', 'profile_revealed',
        'marketing_consent_granted', 'marketing_consent_withdrawn'
    )),
    session_id UUID,
    channel TEXT NOT NULL,
    occurred_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX person_events_user_idx ON auth.person_events (user_id, occurred_at DESC, id DESC);
