SET LOCAL lock_timeout = '3s';

-- A proposal with a state is the record that already exists, with who made it, the deadline and the state in `details`.
-- The records from before have none, and stay so.
ALTER TABLE customers.activities DROP CONSTRAINT activities_kind_check;
ALTER TABLE customers.activities ADD CONSTRAINT activities_kind_check CHECK (kind IN (
    'call', 'message', 'visit', 'proposal', 'note',
    'deal_created', 'stage_changed', 'value_changed',
    'assignee_added', 'assignee_removed',
    'party_added', 'party_removed', 'party_role_changed',
    'deal_closed', 'deal_lost', 'deal_reopened', 'site_form',
    'ownership_requested', 'ownership_answered',
    'contact_edited', 'contact_merged', 'contact_assigned', 'deal_edited',
    'referral_changed', 'referral_removed',
    'proposal_answered'
)) NOT VALID;
