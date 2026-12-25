SET LOCAL lock_timeout = '3s';

-- A notice may be about a property that another module has: no foreign key to it.
ALTER TABLE customers.owner_notices ALTER COLUMN contact_id DROP NOT NULL;
ALTER TABLE customers.owner_notices ADD COLUMN property_id UUID;

ALTER TABLE customers.owner_notices DROP CONSTRAINT owner_notices_kind_check;
ALTER TABLE customers.owner_notices ADD CONSTRAINT owner_notices_kind_check CHECK (kind IN (
    'contact_edited', 'contact_merged', 'contact_assigned', 'contact_exported',
    'deal_edited', 'deal_moved', 'deal_closed', 'deal_lost', 'deal_reopened',
    'request_opened', 'request_accepted', 'request_refused', 'request_cancelled',
    'erasure_requested', 'erasure_contested', 'erasure_attached', 'erasure_cancelled',
    'erasure_applied', 'erasure_fallen', 'erasure_term_ending', 'erasure_question', 'erasure_retained',
    'customer_request',
    'property_edited', 'property_status_changed'
));
ALTER TABLE customers.owner_notices ADD CONSTRAINT owner_notices_customer_or_property CHECK (
    (contact_id IS NULL) = (kind IN ('property_edited', 'property_status_changed'))
    AND (contact_id IS NULL) = (property_id IS NOT NULL)
);

-- What the same person changes in one property on the same day is one notice, until it is seen.
CREATE UNIQUE INDEX owner_notices_one_of_property ON customers.owner_notices (
    workspace_id, property_id, member_id, actor_member_id, kind,
    ((occurred_at AT TIME ZONE 'America/Sao_Paulo')::date)
) WHERE property_id IS NOT NULL AND seen_at IS NULL;
