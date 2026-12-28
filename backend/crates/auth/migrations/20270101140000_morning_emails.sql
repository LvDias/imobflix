SET LOCAL lock_timeout = '3s';

ALTER TABLE auth.person_events DROP CONSTRAINT person_events_event_check;
ALTER TABLE auth.person_events ADD CONSTRAINT person_events_event_check CHECK (event IN (
    'session_started', 'session_ended', 'all_sessions_ended', 'session_ended_token_reused',
    'password_changed', 'password_recovered',
    'two_factor_enabled', 'two_factor_disabled', 'recovery_code_used',
    'email_changed', 'phone_changed',
    'profile_changed', 'bank_details_changed', 'profile_revealed',
    'marketing_consent_granted', 'marketing_consent_withdrawn',
    'data_downloaded',
    'morning_email_turned_on', 'morning_email_turned_off'
)) NOT VALID;

-- Only who turned it on once. "day" is the last one looked at; the others are of that day.
CREATE TABLE auth.morning_emails (
    user_id UUID PRIMARY KEY REFERENCES auth.users (id),
    is_on BOOLEAN NOT NULL,
    day DATE NOT NULL,
    email_id UUID NOT NULL,
    attempts INTEGER NOT NULL,
    next_attempt_at TIMESTAMPTZ NOT NULL,
    done_at TIMESTAMPTZ
);
