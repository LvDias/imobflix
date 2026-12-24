SET LOCAL lock_timeout = '3s';

-- After a departure nobody is in charge until someone of the account takes it.
ALTER TABLE customers.follow_ups ALTER COLUMN assignee_id DROP NOT NULL;

CREATE UNIQUE INDEX departures_workspace_unique ON customers.departures (workspace_id, id);
-- What this person accepted. Null: no acceptance was ever recorded.
ALTER TABLE customers.departures ADD COLUMN hold_days SMALLINT CHECK (hold_days BETWEEN 1 AND 180);

-- What goes, decided at the departure. No screen of the agency reads these tables.
CREATE TABLE customers.departure_contacts (
    workspace_id UUID NOT NULL,
    departure_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    -- Null while a held deal keeps the customer in the agency.
    left_at TIMESTAMPTZ,
    PRIMARY KEY (departure_id, contact_id),
    FOREIGN KEY (workspace_id, departure_id) REFERENCES customers.departures (workspace_id, id),
    FOREIGN KEY (workspace_id, contact_id) REFERENCES customers.contacts (workspace_id, id)
);
CREATE INDEX departure_contacts_contact_idx ON customers.departure_contacts (workspace_id, contact_id);

CREATE TABLE customers.departure_fields (
    workspace_id UUID NOT NULL,
    departure_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    block TEXT NOT NULL CHECK (block IN
        ('name', 'whatsapp', 'email', 'document', 'rg', 'address', 'birth_date', 'marital_status', 'profession')),
    -- The day the agency changed what the broker had recorded.
    changed_on DATE,
    -- Encrypted. Null: the value is the one of the customer, whom nobody changes any more.
    value BYTEA,
    PRIMARY KEY (departure_id, contact_id, block),
    FOREIGN KEY (departure_id, contact_id) REFERENCES customers.departure_contacts (departure_id, contact_id)
);
CREATE INDEX departure_fields_contact_idx ON customers.departure_fields (workspace_id, contact_id);

CREATE UNIQUE INDEX contact_documents_workspace_unique ON customers.contact_documents (workspace_id, id);
CREATE TABLE customers.departure_files (
    workspace_id UUID NOT NULL,
    departure_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    document_id UUID NOT NULL,
    PRIMARY KEY (departure_id, contact_id, document_id),
    FOREIGN KEY (departure_id, contact_id) REFERENCES customers.departure_contacts (departure_id, contact_id),
    FOREIGN KEY (workspace_id, document_id) REFERENCES customers.contact_documents (workspace_id, id)
);
CREATE INDEX departure_files_document_idx ON customers.departure_files (workspace_id, document_id);

CREATE TABLE customers.departure_deals (
    workspace_id UUID NOT NULL,
    departure_id UUID NOT NULL,
    deal_id UUID NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('left', 'held', 'closed')),
    -- Whether the broker could open it that day: the rows of who attended it are gone.
    was_seen BOOLEAN NOT NULL,
    held_by_proposal BOOLEAN NOT NULL,
    held_by_documentation BOOLEAN NOT NULL,
    held_until DATE,
    PRIMARY KEY (departure_id, deal_id),
    CONSTRAINT departure_deals_hold_has_a_reason CHECK ((status = 'held') = (held_by_proposal OR held_by_documentation)),
    CONSTRAINT departure_deals_only_a_hold_ends CHECK (status = 'held' OR held_until IS NULL),
    FOREIGN KEY (workspace_id, departure_id) REFERENCES customers.departures (workspace_id, id),
    FOREIGN KEY (workspace_id, deal_id) REFERENCES customers.deals (workspace_id, id)
);
CREATE INDEX departure_deals_deal_idx ON customers.departure_deals (workspace_id, deal_id);
