SET LOCAL lock_timeout = '3s';

-- The follow-ups the broker was in charge of: the departure leaves the open ones with nobody.
CREATE TABLE customers.departure_follow_ups (
    workspace_id UUID NOT NULL,
    departure_id UUID NOT NULL,
    follow_up_id UUID NOT NULL,
    PRIMARY KEY (departure_id, follow_up_id),
    FOREIGN KEY (workspace_id, departure_id) REFERENCES customers.departures (workspace_id, id),
    FOREIGN KEY (workspace_id, follow_up_id) REFERENCES customers.follow_ups (workspace_id, id)
);

-- A customer on the way to the broker, written whole and only after every file was checked.
-- Nobody opens it, and no screen of the agency reads it.
CREATE TABLE customers.departure_packages (
    id UUID PRIMARY KEY,
    -- The account they left. It is never in a route, a log or an answer.
    workspace_id UUID NOT NULL,
    departure_id UUID NOT NULL,
    -- Without a foreign key: the package does not depend on the original.
    contact_id UUID NOT NULL,
    -- Encrypted for this package.
    content BYTEA,
    checked_at TIMESTAMPTZ NOT NULL,
    arrived_at TIMESTAMPTZ,
    erased_at TIMESTAMPTZ,
    UNIQUE (departure_id, contact_id),
    FOREIGN KEY (workspace_id, departure_id) REFERENCES customers.departures (workspace_id, id),
    CONSTRAINT departure_packages_one_end CHECK (num_nonnulls(arrived_at, erased_at) <= 1),
    CONSTRAINT departure_packages_content_until_the_end CHECK (
        (content IS NOT NULL) = (arrived_at IS NULL AND erased_at IS NULL)
    )
);
CREATE INDEX departure_packages_contact_idx ON customers.departure_packages (workspace_id, contact_id);
CREATE INDEX departure_packages_waiting_idx ON customers.departure_packages (checked_at, id) WHERE content IS NOT NULL;

-- What may be erased alone has a row of its own.
CREATE TABLE customers.departure_package_fields (
    workspace_id UUID NOT NULL,
    package_id UUID NOT NULL REFERENCES customers.departure_packages (id),
    block TEXT NOT NULL CHECK (block IN
        ('name', 'whatsapp', 'email', 'document', 'rg', 'address', 'birth_date', 'marital_status', 'profession')),
    -- The day the agency changed what the broker had recorded.
    changed_on DATE,
    value BYTEA NOT NULL,
    PRIMARY KEY (package_id, block)
);

-- One for the departure, whoever of its customers arrives first.
CREATE TABLE customers.departure_package_deals (
    workspace_id UUID NOT NULL,
    departure_id UUID NOT NULL,
    deal_id UUID NOT NULL,
    content BYTEA NOT NULL,
    PRIMARY KEY (departure_id, deal_id),
    FOREIGN KEY (workspace_id, departure_id) REFERENCES customers.departures (workspace_id, id)
);
CREATE INDEX departure_package_deals_deal_idx ON customers.departure_package_deals (workspace_id, deal_id);

CREATE TABLE customers.departure_package_files (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    package_id UUID NOT NULL REFERENCES customers.departure_packages (id),
    document_id UUID NOT NULL,
    -- Encrypted: the name, the kind and the type.
    details BYTEA NOT NULL,
    -- Null: the file no longer existed at the origin.
    storage_key TEXT UNIQUE,
    sha256 BYTEA CHECK (octet_length(sha256) = 32),
    UNIQUE (package_id, document_id),
    CONSTRAINT departure_package_files_copy_is_checked CHECK ((storage_key IS NULL) = (sha256 IS NULL))
);
CREATE INDEX departure_package_files_document_idx ON customers.departure_package_files (workspace_id, document_id);
