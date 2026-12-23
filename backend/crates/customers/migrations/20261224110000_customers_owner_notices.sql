SET LOCAL lock_timeout = '3s';

-- No foreign key to contacts: a deal is locked before the notice about it, and a merge locks the
-- contact before the deal, so the key would make the two wait for each other.
CREATE TABLE customers.owner_notices (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    member_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    deal_id UUID,
    kind TEXT NOT NULL CHECK (kind IN (
        'contact_edited', 'contact_merged', 'contact_assigned', 'contact_exported',
        'deal_edited', 'deal_moved', 'deal_closed', 'deal_lost', 'deal_reopened',
        'request_opened', 'request_accepted', 'request_refused', 'request_cancelled'
    )),
    actor_member_id UUID,
    fields TEXT[] NOT NULL DEFAULT '{}',
    removed_user_ids UUID[] NOT NULL DEFAULT '{}',
    previous_value BYTEA,
    occurred_at TIMESTAMPTZ NOT NULL,
    seen_at TIMESTAMPTZ,
    emailed_on DATE,
    CONSTRAINT owner_notices_nobody_named_only_when_cancelled CHECK (
        actor_member_id IS NOT NULL OR kind = 'request_cancelled'
    ),
    CONSTRAINT owner_notices_never_about_themselves CHECK (member_id <> actor_member_id),
    FOREIGN KEY (workspace_id, deal_id) REFERENCES customers.deals (workspace_id, id)
);

CREATE INDEX owner_notices_list_idx ON customers.owner_notices (workspace_id, member_id, occurred_at DESC, id DESC);
CREATE INDEX owner_notices_contact_idx ON customers.owner_notices (workspace_id, contact_id);
CREATE INDEX owner_notices_to_email_idx ON customers.owner_notices (workspace_id, member_id)
    WHERE seen_at IS NULL AND emailed_on IS NULL;

CREATE TABLE customers.owner_notice_emails (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    member_id UUID NOT NULL,
    day DATE NOT NULL,
    attempts INTEGER NOT NULL,
    next_attempt_at TIMESTAMPTZ NOT NULL,
    sent_at TIMESTAMPTZ,
    UNIQUE (workspace_id, member_id, day)
);
