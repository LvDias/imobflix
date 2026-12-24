SET LOCAL lock_timeout = '3s';

ALTER TABLE customers.lead_form_consents
    ADD COLUMN notice TEXT,
    ADD COLUMN policy_url TEXT CHECK (char_length(policy_url) <= 500),
    ADD COLUMN policy_name TEXT CHECK (policy_url IS NOT NULL OR policy_name IS NULL);

ALTER TABLE customers.lead_submissions ALTER COLUMN consent_version DROP NOT NULL;
