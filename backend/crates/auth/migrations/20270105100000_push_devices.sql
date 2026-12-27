SET LOCAL lock_timeout = '3s';

-- The browsers that get the reminders with the site closed, one for each session: nobody signed out has one.
CREATE TABLE auth.push_devices (
    session_id UUID PRIMARY KEY REFERENCES auth.sessions (id),
    -- The address and the keys that the browser gave, encrypted.
    subscription BYTEA NOT NULL,
    -- One browser is in one session: whoever signs in there next takes the place of the one before.
    endpoint_hash TEXT NOT NULL UNIQUE,
    -- The hours ahead already told to it.
    told TIMESTAMPTZ[] NOT NULL DEFAULT '{}',
    created_at TIMESTAMPTZ NOT NULL
);
