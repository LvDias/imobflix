SET LOCAL lock_timeout = '3s';

CREATE UNIQUE INDEX activities_accepted_proposal_unique ON customers.activities (workspace_id, deal_id)
    WHERE kind = 'proposal' AND deleted_at IS NULL AND details -> 'proposal' ->> 'status' = 'accepted';
