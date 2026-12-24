SET LOCAL lock_timeout = '3s';

CREATE TABLE customers.hold_facts (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    deal_id UUID NOT NULL,
    member_id UUID NOT NULL,
    reason TEXT NOT NULL CHECK (reason IN ('proposal', 'documentation')),
    activity_id UUID,
    recorded_at TIMESTAMPTZ NOT NULL,
    ended_at TIMESTAMPTZ,
    ended_by_member_id UUID,
    CHECK (ended_by_member_id IS NULL OR ended_at IS NOT NULL),
    FOREIGN KEY (workspace_id, deal_id) REFERENCES customers.deals (workspace_id, id),
    FOREIGN KEY (workspace_id, activity_id) REFERENCES customers.activities (workspace_id, id)
);

CREATE INDEX hold_facts_deal_idx ON customers.hold_facts (workspace_id, deal_id);
