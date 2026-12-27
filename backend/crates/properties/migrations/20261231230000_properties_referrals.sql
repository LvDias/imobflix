SET LOCAL lock_timeout = '3s';

-- Who referred a property: at most one, a customer of the account and never an owner of it, which the writes check.
-- The state is never here: it comes from the status of the property. Nobody in referrer_id: that person was erased.
CREATE TABLE properties.referrals (
    workspace_id UUID NOT NULL,
    property_id UUID NOT NULL,
    referrer_id UUID,
    note TEXT CHECK (char_length(note) BETWEEN 1 AND 500),
    recorded_at TIMESTAMPTZ NOT NULL,
    recorded_by_member_id UUID NOT NULL,
    invalidated_at TIMESTAMPTZ,
    invalid_reason TEXT CHECK (char_length(invalid_reason) BETWEEN 1 AND 500),
    version BIGINT NOT NULL DEFAULT 1,
    PRIMARY KEY (workspace_id, property_id),
    CONSTRAINT referrals_only_invalid_has_reason CHECK (invalid_reason IS NULL OR invalidated_at IS NOT NULL),
    FOREIGN KEY (workspace_id, property_id) REFERENCES properties.properties (workspace_id, id)
);

CREATE INDEX referrals_referrer_idx ON properties.referrals (workspace_id, referrer_id, recorded_at DESC);

-- Why a referral changed or was removed, and who it was about: only who sees all of them reads the reason.
ALTER TABLE properties.history
    ADD COLUMN referral_reason TEXT CHECK (char_length(referral_reason) BETWEEN 1 AND 500),
    ADD COLUMN referrer_ids UUID[],
    ADD CONSTRAINT history_referral_check CHECK ((referral_reason IS NULL) = (referrer_ids IS NULL)),
    DROP CONSTRAINT history_sections_check,
    ADD CONSTRAINT history_sections_check CHECK (sections <@ ARRAY['purpose_and_title', 'prices', 'features', 'location', 'description', 'private_notes', 'owners', 'registry_number', 'captor', 'side', 'referral']);

CREATE INDEX history_referrers_idx ON properties.history USING gin (referrer_ids) WHERE referrer_ids IS NOT NULL;
