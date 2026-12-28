SET LOCAL lock_timeout = '3s';

-- The open proposals that Início lists.
CREATE INDEX activities_open_proposals_idx ON customers.activities (workspace_id, deal_id)
    WHERE kind = 'proposal' AND deleted_at IS NULL AND details -> 'proposal' ->> 'status' = 'open';
