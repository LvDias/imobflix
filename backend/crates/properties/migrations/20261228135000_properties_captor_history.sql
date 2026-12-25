SET LOCAL lock_timeout = '3s';

ALTER TABLE properties.history
    DROP CONSTRAINT history_sections_check,
    ADD CONSTRAINT history_sections_check CHECK (sections <@ ARRAY['purpose_and_title', 'prices', 'features', 'location', 'description', 'private_notes', 'owners', 'registry_number', 'captor']);
