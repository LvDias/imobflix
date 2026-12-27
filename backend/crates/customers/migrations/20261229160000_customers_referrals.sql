SET LOCAL lock_timeout = '3s';

-- Who referred a customer: at most one, and another customer of the account. The state is never here: it comes
-- from the deals that the reader sees. It goes with either record, so an account that is erased leaves none.
CREATE TABLE customers.referrals (
    workspace_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    referrer_id UUID NOT NULL,
    note TEXT CHECK (char_length(note) BETWEEN 1 AND 500),
    recorded_at TIMESTAMPTZ NOT NULL,
    recorded_by_user_id UUID NOT NULL,
    invalidated_at TIMESTAMPTZ,
    invalid_reason TEXT CHECK (char_length(invalid_reason) BETWEEN 1 AND 500),
    version BIGINT NOT NULL DEFAULT 1,
    PRIMARY KEY (workspace_id, contact_id),
    CONSTRAINT referrals_nobody_refers_themselves CHECK (contact_id <> referrer_id),
    CONSTRAINT referrals_only_invalid_has_reason CHECK (invalid_reason IS NULL OR invalidated_at IS NOT NULL),
    FOREIGN KEY (workspace_id, contact_id) REFERENCES customers.contacts (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, referrer_id) REFERENCES customers.contacts (workspace_id, id) ON DELETE CASCADE
);

CREATE INDEX referrals_referrer_idx ON customers.referrals (workspace_id, referrer_id, recorded_at DESC);

ALTER TABLE customers.activities DROP CONSTRAINT activities_kind_check;
ALTER TABLE customers.activities ADD CONSTRAINT activities_kind_check CHECK (kind IN (
    'call', 'message', 'visit', 'proposal', 'note',
    'deal_created', 'stage_changed', 'value_changed',
    'assignee_added', 'assignee_removed',
    'party_added', 'party_removed', 'party_role_changed',
    'deal_closed', 'deal_lost', 'deal_reopened', 'site_form',
    'ownership_requested', 'ownership_answered',
    'contact_edited', 'contact_merged', 'contact_assigned', 'deal_edited',
    'referral_changed', 'referral_removed'
)) NOT VALID;
