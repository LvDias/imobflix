ALTER TABLE customers.contacts
    ADD COLUMN merged_into_id UUID,
    ADD COLUMN anonymized_at TIMESTAMPTZ,
    ADD CONSTRAINT contacts_merged_into_fkey
        FOREIGN KEY (workspace_id, merged_into_id) REFERENCES customers.contacts (workspace_id, id),
    ADD CONSTRAINT contacts_merged_into_another CHECK (merged_into_id <> id),
    ADD CONSTRAINT contacts_gone_after_privacy CHECK (
        deleted_at IS NOT NULL OR num_nonnulls(merged_into_id, anonymized_at) = 0
    );

ALTER TABLE customers.activities
    ADD COLUMN version BIGINT NOT NULL DEFAULT 1;

CREATE INDEX contacts_merged_into_idx ON customers.contacts (workspace_id, merged_into_id)
    WHERE merged_into_id IS NOT NULL;
