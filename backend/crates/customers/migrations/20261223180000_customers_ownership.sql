ALTER TABLE customers.contacts
    ADD COLUMN ownership TEXT CHECK (ownership IN ('broker', 'agency')),
    ADD COLUMN owner_member_id UUID,
    ADD COLUMN assignee_member_id UUID,
    ADD COLUMN transferred_at TIMESTAMPTZ,
    ADD COLUMN ownership_reviewed_at TIMESTAMPTZ,
    ADD COLUMN ownership_reviewed_as_repeated BOOLEAN,
    ADD CONSTRAINT contacts_owner_of_ownership CHECK (
        (ownership IS NOT DISTINCT FROM 'broker') = (owner_member_id IS NOT NULL)
    ),
    ADD CONSTRAINT contacts_assignee_needs_ownership CHECK (
        assignee_member_id IS NULL OR ownership IS NOT NULL
    ),
    ADD CONSTRAINT contacts_review_is_whole CHECK (
        (ownership_reviewed_at IS NULL) = (ownership_reviewed_as_repeated IS NULL)
    );

ALTER TABLE customers.deals ADD COLUMN transferred_at TIMESTAMPTZ;

ALTER TABLE customers.contact_documents ADD COLUMN sender_member_id UUID;

CREATE TABLE customers.contact_data_facts (
    workspace_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    block TEXT NOT NULL CHECK (block IN ('document', 'rg', 'address', 'birth_date', 'marital_status', 'profession')),
    member_id UUID NOT NULL,
    recorded_at TIMESTAMPTZ NOT NULL,
    replaced_at TIMESTAMPTZ,
    kept_value BYTEA,
    PRIMARY KEY (contact_id, block, member_id),
    CONSTRAINT contact_data_facts_keep_only_replaced CHECK (kept_value IS NULL OR replaced_at IS NOT NULL),
    FOREIGN KEY (workspace_id, contact_id) REFERENCES customers.contacts (workspace_id, id)
);

CREATE INDEX contact_data_facts_kept_idx ON customers.contact_data_facts (replaced_at) WHERE kept_value IS NOT NULL;

CREATE UNIQUE INDEX contacts_document_without_ownership_unique ON customers.contacts (workspace_id, document)
    WHERE ownership IS NULL AND deleted_at IS NULL AND transferred_at IS NULL;
CREATE UNIQUE INDEX contacts_document_of_broker_unique ON customers.contacts (workspace_id, owner_member_id, document)
    WHERE ownership = 'broker' AND deleted_at IS NULL AND transferred_at IS NULL;
CREATE UNIQUE INDEX contacts_document_of_agency_unique ON customers.contacts (workspace_id, assignee_member_id, document)
    WHERE ownership = 'agency' AND assignee_member_id IS NOT NULL AND deleted_at IS NULL AND transferred_at IS NULL;
DROP INDEX customers.contacts_document_unique;

CREATE INDEX contacts_document_idx ON customers.contacts (workspace_id, document) WHERE deleted_at IS NULL;
CREATE INDEX contacts_owner_idx ON customers.contacts (workspace_id, owner_member_id)
    WHERE owner_member_id IS NOT NULL AND deleted_at IS NULL;
CREATE INDEX contacts_assignee_idx ON customers.contacts (workspace_id, assignee_member_id)
    WHERE assignee_member_id IS NOT NULL AND deleted_at IS NULL;
