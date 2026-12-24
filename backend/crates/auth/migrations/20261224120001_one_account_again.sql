SET LOCAL lock_timeout = '3s';

CREATE UNIQUE INDEX members_user_key ON auth.members (user_id) WHERE deleted_at IS NULL;
