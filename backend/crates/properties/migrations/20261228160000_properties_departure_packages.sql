SET LOCAL lock_timeout = '3s';

-- A property on the way to the broker who left, written whole and only after every file was checked. Nobody opens it,
-- and no screen of the agency reads it. Without a foreign key to the original, which the copy does not depend on.
CREATE TABLE properties.departure_packages (
    id UUID PRIMARY KEY,
    -- The account it left. It is never in a route, a log or an answer.
    workspace_id UUID NOT NULL,
    departure_id UUID NOT NULL,
    property_id UUID NOT NULL,
    -- Encrypted for this package.
    content BYTEA,
    checked_at TIMESTAMPTZ NOT NULL,
    arrived_at TIMESTAMPTZ,
    arrived_as UUID,
    erased_at TIMESTAMPTZ,
    -- As in departure_properties: a property leaves only once.
    UNIQUE (workspace_id, property_id),
    CONSTRAINT departure_packages_one_end CHECK (num_nonnulls(arrived_at, erased_at) <= 1),
    CONSTRAINT departure_packages_content_until_the_end CHECK (
        (content IS NOT NULL) = (arrived_at IS NULL AND erased_at IS NULL)),
    CONSTRAINT departure_packages_arrived_as_check CHECK ((arrived_at IS NULL) = (arrived_as IS NULL))
);

CREATE INDEX departure_packages_waiting_idx ON properties.departure_packages (checked_at, id) WHERE content IS NOT NULL;

-- One row for each person and role: erasing somebody is a DELETE, and never opens the rest.
CREATE TABLE properties.departure_package_people (
    workspace_id UUID NOT NULL,
    package_id UUID NOT NULL REFERENCES properties.departure_packages (id),
    contact_id UUID NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('owner', 'signer', 'landlord', 'tenant', 'guarantor', 'receiver')),
    -- The original property, authorization, rental or transfer.
    of_id UUID NOT NULL,
    PRIMARY KEY (package_id, contact_id, role, of_id)
);

CREATE INDEX departure_package_people_contact_idx ON properties.departure_package_people (workspace_id, contact_id);

CREATE TABLE properties.departure_package_files (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    package_id UUID NOT NULL REFERENCES properties.departure_packages (id),
    kind TEXT NOT NULL CHECK (kind IN ('photo', 'photo_version', 'document', 'authorization', 'rental_file')),
    -- The original photo, document, authorization or file of a rental.
    of_id UUID NOT NULL,
    -- Of a photo_version: its width.
    width INTEGER CHECK (width > 0),
    -- Encrypted: the name, the type, the caption.
    details BYTEA NOT NULL,
    -- Empty when it may be of somebody who does not go: only the line arrives.
    storage_key TEXT UNIQUE,
    sha256 BYTEA CHECK (octet_length(sha256) = 32),
    size_bytes BIGINT CHECK (size_bytes > 0),
    arrived_at TIMESTAMPTZ,
    CONSTRAINT departure_package_files_copied_once UNIQUE NULLS NOT DISTINCT (package_id, kind, of_id, width),
    CONSTRAINT departure_package_files_version_check CHECK ((kind = 'photo_version') = (width IS NOT NULL)),
    CONSTRAINT departure_package_files_copy_is_checked CHECK (num_nulls(storage_key, sha256, size_bytes) IN (0, 3))
);

-- Not encrypted: who was in one that ended less than 5 years ago is not erased, and the rule never opens the package.
CREATE TABLE properties.departure_package_rentals (
    workspace_id UUID NOT NULL,
    package_id UUID NOT NULL REFERENCES properties.departure_packages (id),
    rental_id UUID NOT NULL,
    ended_on DATE NOT NULL,
    PRIMARY KEY (package_id, rental_id)
);

CREATE TABLE properties.arrivals (
    -- The individual account.
    workspace_id UUID NOT NULL,
    property_id UUID PRIMARY KEY,
    -- Of the other account: it is never in a route, a log or an answer.
    package_id UUID NOT NULL UNIQUE,
    arrived_at TIMESTAMPTZ NOT NULL,
    missing_files TEXT[] NOT NULL,
    FOREIGN KEY (workspace_id, property_id) REFERENCES properties.properties (workspace_id, id)
);

ALTER TABLE properties.departure_properties
    ADD COLUMN original_erased_at TIMESTAMPTZ,
    ADD CONSTRAINT departure_properties_erased_after_leaving CHECK (original_erased_at IS NULL OR left_at IS NOT NULL);

-- What happened before a property arrived came without its author, and without details when it was somebody else.
ALTER TABLE properties.history
    ADD COLUMN has_arrived BOOLEAN NOT NULL DEFAULT false,
    DROP CONSTRAINT history_changed_by_check,
    ADD CONSTRAINT history_changed_by_check CHECK (changed_by_member_id IS NOT NULL OR kind = 'status_changed' OR has_arrived),
    DROP CONSTRAINT history_check,
    ADD CONSTRAINT history_statuses_check CHECK (
        (kind = 'status_changed') = (from_status IS NOT NULL AND to_status IS NOT NULL)
        OR (has_arrived AND num_nonnulls(from_status, to_status) = 0)),
    DROP CONSTRAINT history_check1,
    ADD CONSTRAINT history_updated_sections_check CHECK (
        (kind = 'updated') = (cardinality(sections) > 0) OR (has_arrived AND cardinality(sections) = 0));

ALTER TABLE properties.price_changes
    ADD COLUMN has_arrived BOOLEAN NOT NULL DEFAULT false,
    ALTER COLUMN changed_by_member_id DROP NOT NULL,
    ADD CONSTRAINT price_changes_changed_by_check CHECK (changed_by_member_id IS NOT NULL OR has_arrived),
    DROP CONSTRAINT price_changes_check,
    ADD CONSTRAINT price_changes_amounts_check CHECK (
        from_cents IS DISTINCT FROM to_cents OR (has_arrived AND from_cents IS NULL));

ALTER TABLE properties.authorization_events
    ADD COLUMN has_arrived BOOLEAN NOT NULL DEFAULT false,
    ALTER COLUMN member_id DROP NOT NULL,
    ADD CONSTRAINT authorization_events_member_check CHECK (member_id IS NOT NULL OR has_arrived);

ALTER TABLE properties.rental_events
    ADD COLUMN has_arrived BOOLEAN NOT NULL DEFAULT false,
    ALTER COLUMN member_id DROP NOT NULL,
    ADD CONSTRAINT rental_events_member_check CHECK (member_id IS NOT NULL OR has_arrived);

ALTER TABLE properties.rental_month_records
    ADD COLUMN has_arrived BOOLEAN NOT NULL DEFAULT false,
    ALTER COLUMN recorded_by_member_id DROP NOT NULL,
    ADD CONSTRAINT rental_month_records_recorded_by_check CHECK (recorded_by_member_id IS NOT NULL OR has_arrived);

ALTER TABLE properties.rental_month_events
    ADD COLUMN has_arrived BOOLEAN NOT NULL DEFAULT false,
    ALTER COLUMN member_id DROP NOT NULL,
    ADD CONSTRAINT rental_month_events_member_check CHECK (member_id IS NOT NULL OR has_arrived),
    DROP CONSTRAINT rental_month_events_check,
    ADD CONSTRAINT rental_month_events_amounts_check CHECK (
        CASE WHEN kind IN ('amounts_changed', 'contract_amounts_used') AND NOT (has_arrived AND old_rent_cents IS NULL)
        THEN num_nulls(action_id, old_rent_cents, old_fee_cents, new_rent_cents, new_fee_cents) = 0
        ELSE num_nonnulls(action_id, old_rent_cents, old_condominium_fee_cents, old_property_tax_cents, old_fee_cents,
            new_rent_cents, new_condominium_fee_cents, new_property_tax_cents, new_fee_cents) = 0 END);
