SET LOCAL lock_timeout = '3s';

-- Who owned the registered property of a deal when it closed. It stays after they sell it or the deal is
-- reopened, because their data is kept for 5 years as the data of a party of the deal is.
CREATE TABLE customers.closing_owners (
    workspace_id UUID NOT NULL,
    deal_id UUID NOT NULL,
    closing_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    recorded_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (closing_id, contact_id),
    FOREIGN KEY (workspace_id, deal_id) REFERENCES customers.deals (workspace_id, id),
    FOREIGN KEY (workspace_id, contact_id) REFERENCES customers.contacts (workspace_id, id)
);

CREATE INDEX closing_owners_contact_idx ON customers.closing_owners (workspace_id, contact_id);
CREATE INDEX closing_owners_deal_idx ON customers.closing_owners (workspace_id, deal_id);
