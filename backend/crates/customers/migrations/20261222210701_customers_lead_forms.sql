CREATE TABLE customers.lead_forms (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    public_key UUID NOT NULL UNIQUE,
    name TEXT NOT NULL,
    intent TEXT NOT NULL CHECK (intent IN ('buy', 'sell')),
    sites TEXT[] NOT NULL CHECK (cardinality(sites) BETWEEN 1 AND 10),
    is_active BOOLEAN NOT NULL,
    consent_version INTEGER NOT NULL CHECK (consent_version > 0),
    version BIGINT NOT NULL CHECK (version > 0),
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    UNIQUE (workspace_id, id)
);

CREATE TABLE customers.lead_form_consents (
    workspace_id UUID NOT NULL,
    form_id UUID NOT NULL,
    version INTEGER NOT NULL CHECK (version > 0),
    text TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (workspace_id, form_id, version),
    FOREIGN KEY (workspace_id, form_id) REFERENCES customers.lead_forms (workspace_id, id)
);

CREATE TABLE customers.lead_submissions (
    lead_id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    form_id UUID NOT NULL,
    submission_id UUID NOT NULL,
    consent_version INTEGER NOT NULL,
    page_url TEXT,
    accepted_at TIMESTAMPTZ NOT NULL,
    UNIQUE (form_id, submission_id),
    FOREIGN KEY (workspace_id, lead_id) REFERENCES customers.leads (workspace_id, id),
    FOREIGN KEY (workspace_id, form_id, consent_version)
        REFERENCES customers.lead_form_consents (workspace_id, form_id, version)
);

ALTER TABLE customers.deals ADD COLUMN possible_duplicate BOOLEAN NOT NULL DEFAULT false;

ALTER TABLE customers.activities DROP CONSTRAINT activities_kind_check;
ALTER TABLE customers.activities ADD CONSTRAINT activities_kind_check CHECK (kind IN (
    'call', 'message', 'visit', 'proposal', 'note',
    'deal_created', 'stage_changed', 'value_changed',
    'assignee_added', 'assignee_removed',
    'party_added', 'party_removed', 'party_role_changed',
    'deal_closed', 'deal_lost', 'deal_reopened', 'site_form'
));
