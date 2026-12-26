SET LOCAL lock_timeout = '3s';

-- The sign-in attempt that used the code, so that the same attempt, repeated, still opens the session.
-- Empty when the code was used for anything else, or before this.
ALTER TABLE auth.recovery_codes
    ADD COLUMN used_ticket_hash TEXT,
    ADD CONSTRAINT recovery_codes_ticket_of_used CHECK (used_ticket_hash IS NULL OR used_at IS NOT NULL);
