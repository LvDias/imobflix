SET LOCAL lock_timeout = '3s';

-- A keyed hash of the CPF or CNPJ of who left and whose copy the agency already erased by its term: until the
-- 90th day the agency still finds who asks for a correction or to be erased (criterion 72). Never the number.
ALTER TABLE customers.departure_contacts ADD COLUMN document_hash BYTEA,
    ADD CONSTRAINT departure_contacts_hash_after_the_term CHECK (document_hash IS NULL OR original_erased_at IS NOT NULL);
CREATE INDEX departure_contacts_document_idx ON customers.departure_contacts (workspace_id, document_hash)
    WHERE document_hash IS NOT NULL;
