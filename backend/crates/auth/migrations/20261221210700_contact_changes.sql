CREATE TABLE auth.contact_changes (
    user_id UUID NOT NULL REFERENCES auth.users (id),
    channel TEXT NOT NULL CHECK (channel IN ('email', 'phone')),
    session_id UUID NOT NULL,
    address TEXT NOT NULL,
    address_normalized TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (user_id, channel)
);
