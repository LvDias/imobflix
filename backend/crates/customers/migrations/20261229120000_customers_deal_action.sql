SET LOCAL lock_timeout = '3s';

-- One attempt to register a deal, repeated by the client until an answer arrives, and who sent it. The code itself
-- is not kept: the content is hashed with it, so nothing here leads back to the name or the number of a customer.
ALTER TABLE customers.deals
    ADD COLUMN action_hash BYTEA,
    ADD COLUMN action_content_hash BYTEA,
    ADD COLUMN action_user_id UUID,
    ADD CONSTRAINT deals_action_is_whole CHECK (num_nonnulls(action_hash, action_content_hash, action_user_id) IN (0, 3));
CREATE UNIQUE INDEX deals_action_unique ON customers.deals (workspace_id, action_hash);
