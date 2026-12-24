SET LOCAL lock_timeout = '3s';

CREATE TABLE properties.authorizations (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    property_id UUID NOT NULL,
    action_id UUID NOT NULL,
    purpose TEXT NOT NULL CHECK (purpose IN ('sale', 'rent', 'sale_and_rent')),
    given_to TEXT NOT NULL,
    is_exclusive BOOLEAN NOT NULL,
    exclusive_until DATE,
    starts_on DATE NOT NULL,
    ends_on DATE,
    ended_on DATE,
    fee_cents BIGINT CHECK (fee_cents >= 0),
    fee_percentage NUMERIC(7, 4) CHECK (fee_percentage BETWEEN 0 AND 100),
    file_name TEXT,
    storage_key TEXT UNIQUE,
    content_type TEXT CHECK (content_type IN ('application/pdf', 'image/jpeg', 'image/png', 'image/webp')),
    size_bytes BIGINT CHECK (size_bytes > 0),
    sent_at TIMESTAMPTZ,
    anonymized_signers SMALLINT NOT NULL DEFAULT 0,
    registered_by_member_id UUID NOT NULL,
    version BIGINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL,
    CONSTRAINT authorizations_action_unique UNIQUE (workspace_id, property_id, registered_by_member_id, action_id),
    UNIQUE (workspace_id, id),
    CHECK (ends_on >= starts_on),
    CHECK (ended_on >= starts_on AND (ends_on IS NULL OR ended_on <= ends_on)),
    CHECK (exclusive_until IS NULL OR is_exclusive),
    CHECK (fee_cents IS NULL OR fee_percentage IS NULL),
    CHECK (num_nulls(file_name, storage_key, content_type, size_bytes, sent_at) IN (0, 5)),
    FOREIGN KEY (workspace_id, property_id) REFERENCES properties.properties (workspace_id, id)
);

CREATE INDEX authorizations_property_idx ON properties.authorizations (workspace_id, property_id, starts_on DESC);

CREATE TABLE properties.authorization_signers (
    workspace_id UUID NOT NULL,
    authorization_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    PRIMARY KEY (workspace_id, authorization_id, contact_id),
    FOREIGN KEY (workspace_id, authorization_id) REFERENCES properties.authorizations (workspace_id, id)
);

CREATE INDEX authorization_signers_contact_idx ON properties.authorization_signers (workspace_id, contact_id);

-- Names of fields, never their values.
CREATE TABLE properties.authorization_events (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    authorization_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('registered', 'corrected', 'file_sent', 'file_replaced', 'ended')),
    fields TEXT[] NOT NULL DEFAULT '{}',
    member_id UUID NOT NULL,
    occurred_at TIMESTAMPTZ NOT NULL,
    FOREIGN KEY (workspace_id, authorization_id) REFERENCES properties.authorizations (workspace_id, id)
);

CREATE INDEX authorization_events_idx ON properties.authorization_events (workspace_id, authorization_id, occurred_at DESC, id);
