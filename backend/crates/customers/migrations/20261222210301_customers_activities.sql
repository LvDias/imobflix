CREATE INDEX follow_ups_open_idx ON customers.follow_ups (workspace_id, due_on, due_time, id)
    WHERE completed_at IS NULL AND deleted_at IS NULL;
