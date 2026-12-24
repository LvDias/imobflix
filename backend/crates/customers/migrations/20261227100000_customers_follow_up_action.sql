SET LOCAL lock_timeout = '3s';

-- The code of one attempt to register, repeated by the client until an answer arrives, and who sent it.
ALTER TABLE customers.follow_ups
    ADD COLUMN action_id UUID,
    ADD COLUMN action_user_id UUID,
    ADD CONSTRAINT follow_ups_action_has_a_person CHECK ((action_id IS NULL) = (action_user_id IS NULL));
CREATE UNIQUE INDEX follow_ups_action_unique ON customers.follow_ups (workspace_id, action_id);
