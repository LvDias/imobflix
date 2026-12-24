SET LOCAL lock_timeout = '3s';

-- A deal closed after the request keeps the data only when somebody other than the broker of the
-- request confirms it. The question is one per request.
ALTER TABLE customers.erasure_requests
    ADD COLUMN question_since TIMESTAMPTZ,
    ADD COLUMN question_told_on DATE,
    ADD COLUMN closing_refused_at TIMESTAMPTZ,
    ADD COLUMN closing_refused_by_member_id UUID,
    ADD CONSTRAINT erasure_requests_question_is_whole CHECK (
        (question_since IS NULL) = (question_told_on IS NULL)
        AND (question_since IS NULL OR closing_refused_at IS NULL)
    ),
    ADD CONSTRAINT erasure_requests_refusal_is_whole CHECK (
        (closing_refused_at IS NULL) = (closing_refused_by_member_id IS NULL)
        AND closing_refused_by_member_id IS DISTINCT FROM broker_member_id
    );

-- It counts only while the deal still has this closing: reopening ends it.
CREATE TABLE customers.erasure_closings (
    workspace_id UUID NOT NULL,
    request_id UUID NOT NULL REFERENCES customers.erasure_requests (id),
    deal_id UUID NOT NULL REFERENCES customers.deals (id),
    closing_id UUID NOT NULL,
    closed_by_member_id UUID NOT NULL,
    recorded_at TIMESTAMPTZ NOT NULL,
    confirmed_at TIMESTAMPTZ,
    confirmed_by_member_id UUID,
    PRIMARY KEY (request_id, closing_id),
    CONSTRAINT erasure_closings_confirmation_is_whole CHECK (
        (confirmed_at IS NULL) = (confirmed_by_member_id IS NULL)
    )
);
CREATE INDEX erasure_closings_deal_idx ON customers.erasure_closings (workspace_id, deal_id);

ALTER TABLE customers.owner_notices DROP CONSTRAINT owner_notices_kind_check;
ALTER TABLE customers.owner_notices ADD CONSTRAINT owner_notices_kind_check CHECK (kind IN (
    'contact_edited', 'contact_merged', 'contact_assigned', 'contact_exported',
    'deal_edited', 'deal_moved', 'deal_closed', 'deal_lost', 'deal_reopened',
    'request_opened', 'request_accepted', 'request_refused', 'request_cancelled',
    'erasure_requested', 'erasure_contested', 'erasure_attached', 'erasure_cancelled',
    'erasure_applied', 'erasure_fallen', 'erasure_term_ending', 'erasure_question', 'erasure_retained'
));
ALTER TABLE customers.owner_notices DROP CONSTRAINT owner_notices_nobody_named_only_by_the_system;
ALTER TABLE customers.owner_notices ADD CONSTRAINT owner_notices_nobody_named_only_by_the_system CHECK (
    actor_member_id IS NOT NULL OR kind IN ('request_cancelled', 'erasure_applied', 'erasure_fallen',
        'erasure_term_ending', 'erasure_question', 'erasure_retained')
);
