CREATE SCHEMA IF NOT EXISTS customers;

CREATE FUNCTION customers.search_key(value TEXT) RETURNS TEXT
    LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
    RETURN btrim(regexp_replace(lower(regexp_replace(normalize(value, NFKD), '[\u0300-\u036f]', '', 'g')), '\s+', ' ', 'g'));

CREATE TABLE customers.contacts (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    contact_type TEXT NOT NULL CHECK (contact_type IN ('person', 'company')),
    name TEXT NOT NULL,
    name_key TEXT NOT NULL GENERATED ALWAYS AS (customers.search_key(name)) STORED,
    whatsapp TEXT NOT NULL,
    email TEXT,
    document_type TEXT CHECK (document_type IN ('cpf', 'cnpj')),
    document TEXT,
    rg BYTEA,
    rg_issuer TEXT,
    birth_date DATE,
    marital_status TEXT CHECK (marital_status IN ('single', 'married', 'stable_union', 'divorced', 'separated', 'widowed')),
    profession TEXT,
    zip_code TEXT,
    street TEXT,
    street_number TEXT,
    complement TEXT,
    district TEXT,
    city TEXT,
    state TEXT,
    profiles TEXT[] NOT NULL CHECK (profiles <@ ARRAY['buyer', 'seller', 'investor']),
    notes TEXT,
    first_contact_on DATE NOT NULL,
    source TEXT CHECK (source IN ('organic', 'ad', 'repurchase', 'action', 'agency_list', 'site', 'other')),
    legal_basis TEXT NOT NULL CHECK (legal_basis IN ('consent', 'pre_contract', 'legitimate_interest')),
    external_reference TEXT,
    version BIGINT NOT NULL CHECK (version > 0),
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    deleted_at TIMESTAMPTZ,
    UNIQUE (workspace_id, id),
    CHECK ((document_type IS NULL) = (document IS NULL))
);

CREATE UNIQUE INDEX contacts_document_unique ON customers.contacts (workspace_id, document) WHERE deleted_at IS NULL;
CREATE INDEX contacts_name_idx ON customers.contacts (workspace_id, name_key, id) WHERE deleted_at IS NULL;
CREATE INDEX contacts_whatsapp_idx ON customers.contacts (workspace_id, whatsapp) WHERE deleted_at IS NULL;
CREATE INDEX contacts_email_idx ON customers.contacts (workspace_id, lower(email)) WHERE deleted_at IS NULL;

CREATE TABLE customers.stages (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('new', 'open', 'documentation', 'closed', 'lost')),
    name TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 40),
    name_key TEXT NOT NULL GENERATED ALWAYS AS (customers.search_key(name)) STORED,
    position INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    deleted_at TIMESTAMPTZ,
    UNIQUE (workspace_id, id),
    CONSTRAINT stages_fixed_ends CHECK (
        CASE kind
            WHEN 'new' THEN position = 0
            WHEN 'closed' THEN position = 1000
            WHEN 'lost' THEN position = 1001
            ELSE position BETWEEN 1 AND 999
        END
    ),
    CONSTRAINT stages_fixed_stay CHECK (kind IN ('open', 'documentation') OR deleted_at IS NULL)
);

CREATE UNIQUE INDEX stages_name_unique ON customers.stages (workspace_id, name_key) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX stages_kind_unique ON customers.stages (workspace_id, kind) WHERE kind <> 'open' AND deleted_at IS NULL;

CREATE TABLE customers.deals (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    stage_id UUID NOT NULL,
    position BIGINT NOT NULL,
    property_title TEXT,
    development TEXT,
    floor_plan TEXT,
    property_use TEXT CHECK (property_use IN ('residential', 'commercial')),
    property_type TEXT,
    value_cents BIGINT CHECK (value_cents >= 0),
    description TEXT,
    due_on DATE,
    external_reference TEXT,
    version BIGINT NOT NULL CHECK (version > 0),
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    deleted_at TIMESTAMPTZ,
    UNIQUE (workspace_id, id),
    FOREIGN KEY (workspace_id, stage_id) REFERENCES customers.stages (workspace_id, id)
);

CREATE UNIQUE INDEX deals_position_unique ON customers.deals (stage_id, position) WHERE deleted_at IS NULL;
CREATE INDEX deals_workspace_idx ON customers.deals (workspace_id, updated_at DESC, id DESC) WHERE deleted_at IS NULL;

CREATE TABLE customers.deal_parties (
    workspace_id UUID NOT NULL,
    deal_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('buyer', 'co_buyer', 'seller')),
    position INTEGER NOT NULL,
    PRIMARY KEY (deal_id, contact_id),
    FOREIGN KEY (workspace_id, deal_id) REFERENCES customers.deals (workspace_id, id),
    FOREIGN KEY (workspace_id, contact_id) REFERENCES customers.contacts (workspace_id, id)
);

CREATE INDEX deal_parties_contact_idx ON customers.deal_parties (workspace_id, contact_id);

CREATE TABLE customers.deal_assignees (
    workspace_id UUID NOT NULL,
    deal_id UUID NOT NULL,
    user_id UUID NOT NULL,
    position INTEGER NOT NULL,
    PRIMARY KEY (deal_id, user_id),
    FOREIGN KEY (workspace_id, deal_id) REFERENCES customers.deals (workspace_id, id)
);

CREATE INDEX deal_assignees_user_idx ON customers.deal_assignees (workspace_id, user_id);

CREATE TABLE customers.leads (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    deal_id UUID NOT NULL,
    intent TEXT NOT NULL CHECK (intent IN ('buy', 'sell')),
    source TEXT CHECK (source IN ('organic', 'ad', 'repurchase', 'action', 'agency_list', 'site', 'other')),
    campaign TEXT,
    utm_source TEXT,
    utm_medium TEXT,
    utm_campaign TEXT,
    utm_term TEXT,
    utm_content TEXT,
    property_of_interest TEXT,
    down_payment_cents BIGINT CHECK (down_payment_cents >= 0),
    desired_installment_cents BIGINT CHECK (desired_installment_cents >= 0),
    message TEXT,
    received_at TIMESTAMPTZ NOT NULL,
    external_reference TEXT,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    deleted_at TIMESTAMPTZ,
    UNIQUE (workspace_id, id),
    FOREIGN KEY (workspace_id, contact_id) REFERENCES customers.contacts (workspace_id, id),
    FOREIGN KEY (workspace_id, deal_id) REFERENCES customers.deals (workspace_id, id)
);

CREATE INDEX leads_deal_idx ON customers.leads (workspace_id, deal_id);
CREATE INDEX leads_contact_idx ON customers.leads (workspace_id, contact_id);

CREATE TABLE customers.activities (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    contact_id UUID,
    deal_id UUID,
    author_id UUID,
    kind TEXT NOT NULL CHECK (kind IN (
        'call', 'message', 'visit', 'proposal', 'note',
        'deal_created', 'stage_changed', 'value_changed',
        'assignee_added', 'assignee_removed',
        'party_added', 'party_removed', 'party_role_changed',
        'deal_closed', 'deal_lost', 'deal_reopened'
    )),
    body TEXT,
    amount_cents BIGINT CHECK (amount_cents >= 0),
    details JSONB,
    occurred_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    deleted_at TIMESTAMPTZ,
    UNIQUE (workspace_id, id),
    CHECK (contact_id IS NOT NULL OR deal_id IS NOT NULL),
    FOREIGN KEY (workspace_id, contact_id) REFERENCES customers.contacts (workspace_id, id),
    FOREIGN KEY (workspace_id, deal_id) REFERENCES customers.deals (workspace_id, id)
);

CREATE INDEX activities_deal_idx ON customers.activities (workspace_id, deal_id, occurred_at DESC, id DESC) WHERE deleted_at IS NULL;
CREATE INDEX activities_contact_idx ON customers.activities (workspace_id, contact_id, occurred_at DESC, id DESC) WHERE deleted_at IS NULL;

CREATE TABLE customers.follow_ups (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    deal_id UUID,
    assignee_id UUID NOT NULL,
    action TEXT NOT NULL,
    due_on DATE NOT NULL,
    due_time TIME,
    completed_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    deleted_at TIMESTAMPTZ,
    UNIQUE (workspace_id, id),
    FOREIGN KEY (workspace_id, contact_id) REFERENCES customers.contacts (workspace_id, id),
    FOREIGN KEY (workspace_id, deal_id) REFERENCES customers.deals (workspace_id, id)
);

CREATE INDEX follow_ups_deal_idx ON customers.follow_ups (workspace_id, deal_id, due_on, due_time, id) WHERE deleted_at IS NULL;
CREATE INDEX follow_ups_contact_idx ON customers.follow_ups (workspace_id, contact_id) WHERE deleted_at IS NULL;

CREATE TABLE customers.labels (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    name TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 40),
    name_key TEXT NOT NULL GENERATED ALWAYS AS (customers.search_key(name)) STORED,
    color TEXT NOT NULL CHECK (color IN ('gray', 'red', 'orange', 'mustard', 'green', 'blue', 'purple', 'pink')),
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    deleted_at TIMESTAMPTZ,
    UNIQUE (workspace_id, id)
);

CREATE UNIQUE INDEX labels_name_unique ON customers.labels (workspace_id, name_key) WHERE deleted_at IS NULL;

CREATE TABLE customers.contact_labels (
    workspace_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    label_id UUID NOT NULL,
    PRIMARY KEY (contact_id, label_id),
    FOREIGN KEY (workspace_id, contact_id) REFERENCES customers.contacts (workspace_id, id),
    FOREIGN KEY (workspace_id, label_id) REFERENCES customers.labels (workspace_id, id)
);

CREATE INDEX contact_labels_label_idx ON customers.contact_labels (workspace_id, label_id);

CREATE TABLE customers.deal_labels (
    workspace_id UUID NOT NULL,
    deal_id UUID NOT NULL,
    label_id UUID NOT NULL,
    PRIMARY KEY (deal_id, label_id),
    FOREIGN KEY (workspace_id, deal_id) REFERENCES customers.deals (workspace_id, id),
    FOREIGN KEY (workspace_id, label_id) REFERENCES customers.labels (workspace_id, id)
);

CREATE INDEX deal_labels_label_idx ON customers.deal_labels (workspace_id, label_id);

CREATE TABLE customers.deal_checklist_items (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    deal_id UUID NOT NULL,
    text TEXT NOT NULL,
    done BOOLEAN NOT NULL,
    position INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    deleted_at TIMESTAMPTZ,
    FOREIGN KEY (workspace_id, deal_id) REFERENCES customers.deals (workspace_id, id)
);

CREATE INDEX deal_checklist_items_deal_idx ON customers.deal_checklist_items (workspace_id, deal_id, position, id) WHERE deleted_at IS NULL;

CREATE TABLE customers.contact_documents (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    contact_id UUID,
    deal_id UUID,
    kind TEXT NOT NULL CHECK (kind IN ('identity', 'cpf', 'address_proof', 'income_proof', 'marital_status', 'contract', 'other')),
    file_name TEXT NOT NULL,
    storage_key TEXT NOT NULL UNIQUE,
    content_type TEXT NOT NULL CHECK (content_type IN ('application/pdf', 'image/jpeg', 'image/png', 'image/webp')),
    size_bytes BIGINT NOT NULL CHECK (size_bytes > 0),
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    deleted_at TIMESTAMPTZ,
    CHECK (contact_id IS NOT NULL OR deal_id IS NOT NULL),
    FOREIGN KEY (workspace_id, contact_id) REFERENCES customers.contacts (workspace_id, id),
    FOREIGN KEY (workspace_id, deal_id) REFERENCES customers.deals (workspace_id, id)
);

CREATE INDEX contact_documents_contact_idx ON customers.contact_documents (workspace_id, contact_id) WHERE deleted_at IS NULL;
CREATE INDEX contact_documents_deal_idx ON customers.contact_documents (workspace_id, deal_id) WHERE deleted_at IS NULL;
