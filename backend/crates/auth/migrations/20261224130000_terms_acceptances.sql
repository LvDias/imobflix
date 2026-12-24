SET LOCAL lock_timeout = '3s';

CREATE TABLE auth.terms_acceptances (
    user_id UUID NOT NULL REFERENCES auth.users (id),
    version TEXT NOT NULL,
    accepted_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (user_id, version)
);

INSERT INTO auth.terms_acceptances (user_id, version, accepted_at)
SELECT id, terms_version, terms_accepted_at FROM auth.users
WHERE terms_version IS NOT NULL AND terms_accepted_at IS NOT NULL;
