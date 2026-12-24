SET LOCAL lock_timeout = '3s';

ALTER TABLE properties.properties
    ADD COLUMN anonymized_at TIMESTAMPTZ,
    ADD CONSTRAINT properties_anonymized_check CHECK (anonymized_at IS NULL OR (status = 'off_market' AND NOT title_is_manual AND registry_number IS NULL));

ALTER TABLE properties.history
    ALTER COLUMN changed_by_member_id DROP NOT NULL,
    ADD CONSTRAINT history_changed_by_check CHECK (changed_by_member_id IS NOT NULL OR kind = 'status_changed');
