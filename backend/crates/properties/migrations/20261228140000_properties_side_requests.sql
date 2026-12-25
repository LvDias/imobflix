SET LOCAL lock_timeout = '3s';

ALTER TABLE properties.history
    DROP CONSTRAINT history_sections_check,
    ADD CONSTRAINT history_sections_check CHECK (sections <@ ARRAY['purpose_and_title', 'prices', 'features', 'location', 'description', 'private_notes', 'owners', 'registry_number', 'captor', 'side']);

-- Between the agency and the captor of a property, who both have to agree that it changes side.
CREATE TABLE properties.side_requests (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    property_id UUID NOT NULL,
    belongs_to TEXT NOT NULL CHECK (belongs_to IN ('agency', 'captor')),
    -- When it was asked. The captor asked it, or else is who answers.
    captor_member_id UUID NOT NULL,
    requested_by_member_id UUID NOT NULL,
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'accepted', 'refused', 'cancelled')),
    created_at TIMESTAMPTZ NOT NULL,
    answered_at TIMESTAMPTZ,
    -- Null also when the data of the owner was erased meanwhile.
    answered_by_member_id UUID,
    CONSTRAINT side_requests_answer_check CHECK (
        (status = 'open') = (answered_at IS NULL) AND (answered_by_member_id IS NULL OR status <> 'open')),
    FOREIGN KEY (workspace_id, property_id) REFERENCES properties.properties (workspace_id, id)
);

CREATE UNIQUE INDEX side_requests_open_unique ON properties.side_requests (property_id) WHERE status = 'open';
CREATE INDEX side_requests_property_idx ON properties.side_requests (workspace_id, property_id, created_at DESC);
