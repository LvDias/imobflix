ALTER TABLE customers.contact_documents
    DROP CONSTRAINT contact_documents_kind_check,
    ADD CONSTRAINT contact_documents_kind_check CHECK (
        kind IN ('identity', 'cpf', 'proof_of_address', 'proof_of_income', 'marital_status', 'contract', 'other')
    );
