SET LOCAL lock_timeout = '3s';

ALTER TABLE auth.person_events DROP CONSTRAINT person_events_event_check;
ALTER TABLE auth.person_events ADD CONSTRAINT person_events_event_check CHECK (event IN (
    'session_started', 'session_ended', 'all_sessions_ended', 'session_ended_token_reused',
    'password_changed', 'password_recovered',
    'two_factor_enabled', 'two_factor_disabled', 'recovery_code_used',
    'email_changed', 'phone_changed',
    'profile_changed', 'bank_details_changed', 'profile_revealed',
    'marketing_consent_granted', 'marketing_consent_withdrawn',
    'data_downloaded'
)) NOT VALID;

ALTER TABLE auth.notices DROP CONSTRAINT notices_kind_check;
ALTER TABLE auth.notices ADD CONSTRAINT notices_kind_check CHECK (kind IN (
    'password_changed', 'email_changed', 'phone_changed',
    'two_factor_enabled', 'two_factor_disabled', 'second_step_blocked',
    'data_downloaded'
));

CREATE TABLE auth.previous_emails (
    user_id UUID NOT NULL REFERENCES auth.users (id),
    email TEXT NOT NULL,
    replaced_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (user_id, email)
);
