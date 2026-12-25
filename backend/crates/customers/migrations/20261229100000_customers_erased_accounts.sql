SET LOCAL lock_timeout = '3s';

-- Accounts erased whole, which no longer have a customer to be found by: the cleanup still looks for the files in
-- their folders. Only whoever erases the account writes here, never the API.
CREATE TABLE customers.erased_accounts (
    workspace_id UUID PRIMARY KEY
);
