ALTER TABLE customers.lead_form_consents
    ADD COLUMN notice TEXT,
    ADD COLUMN policy_url TEXT CHECK (char_length(policy_url) <= 500);

ALTER TABLE customers.lead_submissions ALTER COLUMN consent_version DROP NOT NULL;
