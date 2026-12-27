SET LOCAL lock_timeout = '3s';

ALTER TABLE customers.lead_forms ADD COLUMN is_broker_site BOOLEAN NOT NULL DEFAULT false;

CREATE UNIQUE INDEX lead_forms_broker_site ON customers.lead_forms (workspace_id) WHERE is_broker_site;

CREATE TABLE customers.site_lead_notices (
    workspace_id UUID PRIMARY KEY,
    waiting_since TIMESTAMPTZ,
    last_sent_at TIMESTAMPTZ
);
