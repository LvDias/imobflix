SET LOCAL lock_timeout = '3s';

-- It only goes up, when Imobflix closes the account to the others: an address released before never opens again.
ALTER TABLE auth.workspaces ADD COLUMN access_epoch BIGINT NOT NULL DEFAULT 0;
