SET LOCAL lock_timeout = '3s';

CREATE TABLE customers.erasure_requests (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    target TEXT NOT NULL CHECK (target IN ('contact', 'block', 'file')),
    block TEXT CHECK (block IN ('document', 'rg', 'address', 'birth_date', 'marital_status', 'profession')),
    document_id UUID,
    -- Who brought the customer when it was asked: the terms stay theirs if the origin changes.
    broker_member_id UUID NOT NULL,
    requested_by_member_id UUID NOT NULL,
    -- The same person, whom the audit names when the routine applies it.
    requested_by_user_id UUID NOT NULL,
    -- Null only after the whole customer is erased: the text may say who they are.
    reason TEXT CHECK (char_length(reason) BETWEEN 1 AND 500),
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'applied', 'cancelled', 'fallen')),
    created_at TIMESTAMPTZ NOT NULL,
    contest_until DATE NOT NULL,
    contested_at TIMESTAMPTZ,
    contested_by_member_id UUID,
    contest_reason TEXT CHECK (char_length(contest_reason) BETWEEN 1 AND 500),
    attach_until DATE,
    term_told_at TIMESTAMPTZ,
    attachment_key TEXT,
    attachment_sha256 BYTEA CHECK (octet_length(attachment_sha256) = 32),
    attached_at TIMESTAMPTZ,
    attached_by_member_id UUID,
    -- A deal closed after the request keeps the data: from this day on it is applied.
    retained_until DATE,
    closed_at TIMESTAMPTZ,
    cancelled_by_member_id UUID,
    CONSTRAINT erasure_requests_one_target CHECK (
        (target = 'block') = (block IS NOT NULL) AND (target = 'file') = (document_id IS NOT NULL)
    ),
    CONSTRAINT erasure_requests_not_of_the_broker CHECK (requested_by_member_id <> broker_member_id),
    CONSTRAINT erasure_requests_contest_is_whole CHECK (
        (contested_at IS NULL) = (contested_by_member_id IS NULL)
        AND (contested_at IS NULL) = (attach_until IS NULL)
        AND (contested_by_member_id IS NULL OR contested_by_member_id = broker_member_id)
    ),
    CONSTRAINT erasure_requests_attachment_is_whole CHECK (
        (attachment_key IS NULL) = (attached_at IS NULL)
        AND (attachment_key IS NULL) = (attached_by_member_id IS NULL)
        AND (attachment_key IS NULL) = (attachment_sha256 IS NULL)
    ),
    CONSTRAINT erasure_requests_open_is_not_closed CHECK ((status = 'open') = (closed_at IS NULL)),
    -- Cancelled with nobody here: the system did, because the customer was erased another way.
    CONSTRAINT erasure_requests_cancelled_by_someone CHECK (
        status = 'cancelled' OR cancelled_by_member_id IS NULL
    ),
    CONSTRAINT erasure_requests_cancelled_keeps_no_document CHECK (
        status <> 'cancelled' OR attachment_key IS NULL
    ),
    CONSTRAINT erasure_requests_applied_contested_has_the_document CHECK (
        status <> 'applied' OR contested_at IS NULL OR attached_at IS NOT NULL
    ),
    CONSTRAINT erasure_requests_fallen_was_contested_without_it CHECK (
        status <> 'fallen' OR (contested_at IS NOT NULL AND attached_at IS NULL)
    ),
    FOREIGN KEY (workspace_id, contact_id) REFERENCES customers.contacts (workspace_id, id)
);

CREATE UNIQUE INDEX erasure_requests_open_unique ON customers.erasure_requests
    (workspace_id, contact_id, target, block, document_id) NULLS NOT DISTINCT WHERE status = 'open';
CREATE INDEX erasure_requests_contact_idx ON customers.erasure_requests (workspace_id, contact_id);
CREATE INDEX erasure_requests_list_idx ON customers.erasure_requests (workspace_id, created_at DESC, id DESC);
CREATE INDEX erasure_requests_due_idx ON customers.erasure_requests (contest_until) WHERE status = 'open';

-- The e-mail of its own, at most one per customer per day.
CREATE TABLE customers.erasure_request_emails (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    member_id UUID NOT NULL,
    day DATE NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    next_attempt_at TIMESTAMPTZ NOT NULL,
    sent_at TIMESTAMPTZ,
    UNIQUE (workspace_id, contact_id, day)
);
CREATE INDEX erasure_request_emails_to_send_idx ON customers.erasure_request_emails (next_attempt_at)
    WHERE sent_at IS NULL;

ALTER TABLE customers.owner_notices DROP CONSTRAINT owner_notices_kind_check;
ALTER TABLE customers.owner_notices ADD CONSTRAINT owner_notices_kind_check CHECK (kind IN (
    'contact_edited', 'contact_merged', 'contact_assigned', 'contact_exported',
    'deal_edited', 'deal_moved', 'deal_closed', 'deal_lost', 'deal_reopened',
    'request_opened', 'request_accepted', 'request_refused', 'request_cancelled',
    'erasure_requested', 'erasure_contested', 'erasure_attached', 'erasure_cancelled',
    'erasure_applied', 'erasure_fallen', 'erasure_term_ending'
));
-- What the routine does names nobody.
ALTER TABLE customers.owner_notices DROP CONSTRAINT owner_notices_nobody_named_only_when_cancelled;
ALTER TABLE customers.owner_notices ADD CONSTRAINT owner_notices_nobody_named_only_by_the_system CHECK (
    actor_member_id IS NOT NULL OR kind IN ('request_cancelled', 'erasure_applied', 'erasure_fallen', 'erasure_term_ending')
);
