SET LOCAL lock_timeout = '3s';

-- As in follow_ups. Only what a person registers has a code: the history that the system writes leaves it empty.
ALTER TABLE customers.activities
    ADD COLUMN action_id UUID,
    ADD COLUMN action_user_id UUID,
    ADD CONSTRAINT activities_action_has_a_person CHECK ((action_id IS NULL) = (action_user_id IS NULL));
CREATE UNIQUE INDEX activities_action_unique ON customers.activities (workspace_id, action_id);
