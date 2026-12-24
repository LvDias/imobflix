ALTER TABLE properties.properties
    ADD COLUMN anonymized_at TIMESTAMPTZ,
    ADD CONSTRAINT properties_anonymized_check CHECK (anonymized_at IS NULL OR (status = 'off_market' AND NOT title_is_manual AND registry_number IS NULL));
