SET LOCAL lock_timeout = '3s';

-- A customer who arrived in the individual account of a broker who left an agency. What the page
-- tells about the arrival is here, and never which account they came from.
CREATE TABLE customers.arrivals (
    -- The individual account.
    workspace_id UUID NOT NULL,
    contact_id UUID PRIMARY KEY,
    -- Of the other account: it is never in a route, a log or an answer.
    package_id UUID NOT NULL UNIQUE,
    arrived_at TIMESTAMPTZ NOT NULL,
    -- The record of this account that already had the CPF or CNPJ, so it did not repeat here.
    repeated_document_of UUID,
    -- The day the agency changed each block, without values.
    changes JSONB NOT NULL,
    missing_files TEXT[] NOT NULL,
    files_may_name_others BOOLEAN NOT NULL,
    FOREIGN KEY (workspace_id, contact_id) REFERENCES customers.contacts (workspace_id, id),
    FOREIGN KEY (workspace_id, repeated_document_of) REFERENCES customers.contacts (workspace_id, id)
);

-- The deal arrives with the first of its customers, and the others join it. The content is erased
-- with the last one.
ALTER TABLE customers.departure_package_deals
    ADD COLUMN arrived_as UUID,
    ALTER COLUMN content DROP NOT NULL,
    ADD CONSTRAINT departure_package_deals_content_until_the_end CHECK (num_nonnulls(content, arrived_as) > 0);
