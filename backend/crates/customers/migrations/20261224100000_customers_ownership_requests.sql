SET LOCAL lock_timeout = '3s';

CREATE TABLE customers.ownership_requests (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    from_member_id UUID,
    to_member_id UUID,
    side TEXT NOT NULL CHECK (side IN ('broker', 'agency')),
    requested_by_member_id UUID NOT NULL,
    reason TEXT CHECK (char_length(reason) BETWEEN 1 AND 500),
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'accepted', 'refused', 'cancelled')),
    created_at TIMESTAMPTZ NOT NULL,
    answered_at TIMESTAMPTZ,
    answered_by_member_id UUID,
    CONSTRAINT ownership_requests_one_broker CHECK ((from_member_id IS NULL) <> (to_member_id IS NULL)),
    CONSTRAINT ownership_requests_side_is_who_asked CHECK (
        (side = 'broker') = (requested_by_member_id = coalesce(from_member_id, to_member_id))
    ),
    CONSTRAINT ownership_requests_open_has_no_answer CHECK ((status = 'open') = (answered_at IS NULL)),
    CONSTRAINT ownership_requests_nobody_answers_their_own CHECK (
        status NOT IN ('accepted', 'refused')
        OR (answered_by_member_id IS NOT NULL AND answered_by_member_id <> requested_by_member_id)
    ),
    FOREIGN KEY (workspace_id, contact_id) REFERENCES customers.contacts (workspace_id, id)
);

CREATE UNIQUE INDEX ownership_requests_open_unique ON customers.ownership_requests (workspace_id, contact_id)
    WHERE status = 'open';
CREATE INDEX ownership_requests_list_idx ON customers.ownership_requests (workspace_id, created_at DESC, id DESC);

ALTER TABLE customers.activities DROP CONSTRAINT activities_kind_check;
ALTER TABLE customers.activities ADD CONSTRAINT activities_kind_check CHECK (kind IN (
    'call', 'message', 'visit', 'proposal', 'note',
    'deal_created', 'stage_changed', 'value_changed',
    'assignee_added', 'assignee_removed',
    'party_added', 'party_removed', 'party_role_changed',
    'deal_closed', 'deal_lost', 'deal_reopened', 'site_form',
    'ownership_requested', 'ownership_answered',
    'contact_edited', 'contact_merged', 'contact_assigned', 'deal_edited'
)) NOT VALID;
