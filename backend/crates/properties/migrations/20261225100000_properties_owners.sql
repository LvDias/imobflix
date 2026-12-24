SET LOCAL lock_timeout = '3s';

CREATE TABLE properties.owners (
    workspace_id UUID NOT NULL,
    property_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    linked_by_member_id UUID NOT NULL,
    linked_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (workspace_id, property_id, contact_id),
    FOREIGN KEY (workspace_id, property_id) REFERENCES properties.properties (workspace_id, id)
);

CREATE INDEX owners_contact_idx ON properties.owners (workspace_id, contact_id);

ALTER TABLE properties.history
    DROP CONSTRAINT history_sections_check,
    ADD CONSTRAINT history_sections_check CHECK (sections <@ ARRAY['purpose_and_title', 'prices', 'features', 'location', 'description', 'private_notes', 'owners']);
