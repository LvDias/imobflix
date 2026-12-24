SET LOCAL lock_timeout = '3s';

ALTER TABLE properties.properties
    ADD COLUMN registry_number BYTEA,
    ADD COLUMN registry_number_hash BYTEA,
    ADD CONSTRAINT properties_registry_number_check CHECK ((registry_number IS NULL) = (registry_number_hash IS NULL));

CREATE INDEX properties_registry_number_idx ON properties.properties (workspace_id, registry_number_hash)
    WHERE registry_number_hash IS NOT NULL;

ALTER TABLE properties.history
    DROP CONSTRAINT history_sections_check,
    ADD CONSTRAINT history_sections_check CHECK (sections <@ ARRAY['purpose_and_title', 'prices', 'features', 'location', 'description', 'private_notes', 'owners', 'registry_number']);
