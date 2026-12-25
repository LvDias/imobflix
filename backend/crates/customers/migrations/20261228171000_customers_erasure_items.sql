SET LOCAL lock_timeout = '3s';

-- What leaves of the properties is no longer what was confirmed: nothing is erased before somebody confirms again.
ALTER TABLE customers.erasure_requests
    ADD COLUMN items_since TIMESTAMPTZ,
    ADD COLUMN items_told_on DATE,
    ADD CONSTRAINT erasure_requests_items_are_whole CHECK ((items_since IS NULL) = (items_told_on IS NULL));

ALTER TABLE customers.owner_notices DROP CONSTRAINT owner_notices_kind_check;
ALTER TABLE customers.owner_notices ADD CONSTRAINT owner_notices_kind_check CHECK (kind IN (
    'contact_edited', 'contact_merged', 'contact_assigned', 'contact_exported',
    'deal_edited', 'deal_moved', 'deal_closed', 'deal_lost', 'deal_reopened',
    'request_opened', 'request_accepted', 'request_refused', 'request_cancelled',
    'erasure_requested', 'erasure_contested', 'erasure_attached', 'erasure_cancelled',
    'erasure_applied', 'erasure_fallen', 'erasure_term_ending', 'erasure_question', 'erasure_retained',
    'erasure_items', 'customer_request',
    'property_edited', 'property_status_changed'
));
ALTER TABLE customers.owner_notices DROP CONSTRAINT owner_notices_nobody_named_only_by_the_system;
ALTER TABLE customers.owner_notices ADD CONSTRAINT owner_notices_nobody_named_only_by_the_system CHECK (
    actor_member_id IS NOT NULL OR kind IN ('request_cancelled', 'erasure_applied', 'erasure_fallen',
        'erasure_term_ending', 'erasure_question', 'erasure_retained', 'erasure_items', 'customer_request')
);
