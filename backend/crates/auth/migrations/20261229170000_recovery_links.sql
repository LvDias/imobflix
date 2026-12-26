SET LOCAL lock_timeout = '3s';

-- One row for each link, and no longer one for each person: a new link leaves the previous ones working.
-- auth.password_recoveries stays as it is, and nothing reads it anymore.
CREATE TABLE auth.recovery_links (
    token_hash TEXT PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES auth.users (id),
    email_normalized TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL
);
CREATE INDEX recovery_links_user_id_idx ON auth.recovery_links (user_id);
