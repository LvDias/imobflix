SET LOCAL lock_timeout = '3s';

CREATE TABLE properties.rentals (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    property_id UUID NOT NULL,
    action_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('residential', 'commercial', 'vacation')),
    starts_on DATE NOT NULL,
    -- The start, or the day after the previous end once it is renewed.
    term_started_on DATE NOT NULL,
    ends_on DATE,
    -- Before any adjustment.
    rent_cents BIGINT NOT NULL CHECK (rent_cents > 0),
    condominium_fee_cents BIGINT CHECK (condominium_fee_cents >= 0),
    property_tax_cents BIGINT CHECK (property_tax_cents >= 0),
    due_day SMALLINT NOT NULL CHECK (due_day BETWEEN 1 AND 31),
    guarantee TEXT CHECK (guarantee IN ('none', 'deposit', 'guarantor', 'rent_insurance', 'capitalization_bond', 'investment_fund_shares')),
    guarantee_ends_on DATE,
    adjustment_index TEXT,
    next_adjustment_on DATE,
    -- Empty when the person does not manage the rental.
    rent_receiver TEXT CHECK (rent_receiver IN ('broker', 'landlord')),
    fee_cents BIGINT CHECK (fee_cents >= 0),
    fee_percentage NUMERIC(5, 2) CHECK (fee_percentage BETWEEN 0 AND 100),
    fee_base TEXT CHECK (fee_base IN ('rent', 'rent_and_charges')),
    transfer_day SMALLINT CHECK (transfer_day BETWEEN 1 AND 31),
    brokerage_cents BIGINT CHECK (brokerage_cents >= 0),
    ended_on DATE,
    ending_reason TEXT,
    agreed_penalty_cents BIGINT CHECK (agreed_penalty_cents >= 0),
    penalty_cents BIGINT CHECK (penalty_cents >= 0),
    is_renewal_dismissed BOOLEAN NOT NULL DEFAULT false,
    anonymized_parties SMALLINT NOT NULL DEFAULT 0,
    registered_by_member_id UUID NOT NULL,
    version BIGINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL,
    CONSTRAINT rentals_action_unique UNIQUE (workspace_id, action_id),
    UNIQUE (workspace_id, id),
    CHECK (term_started_on >= starts_on),
    CHECK (ends_on >= term_started_on),
    CHECK (ended_on >= starts_on),
    CHECK (rent_receiver IS NOT NULL OR num_nonnulls(fee_cents, fee_percentage, fee_base, transfer_day) = 0),
    CHECK (transfer_day IS NULL OR rent_receiver = 'broker'),
    CHECK (fee_cents IS NULL OR fee_percentage IS NULL),
    CHECK ((fee_percentage IS NULL) = (fee_base IS NULL)),
    CHECK (ended_on IS NOT NULL OR num_nonnulls(ending_reason, agreed_penalty_cents, penalty_cents) = 0),
    CHECK ((agreed_penalty_cents IS NULL) = (penalty_cents IS NULL)),
    FOREIGN KEY (workspace_id, property_id) REFERENCES properties.properties (workspace_id, id)
);

CREATE UNIQUE INDEX rentals_in_force_unique ON properties.rentals (workspace_id, property_id) WHERE ended_on IS NULL;
CREATE INDEX rentals_property_idx ON properties.rentals (workspace_id, property_id, starts_on DESC);

-- What follows goes with the rental, when one registered by mistake is removed.
CREATE TABLE properties.rental_parties (
    workspace_id UUID NOT NULL,
    rental_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('landlord', 'tenant', 'guarantor')),
    PRIMARY KEY (workspace_id, rental_id, contact_id, role),
    FOREIGN KEY (workspace_id, rental_id) REFERENCES properties.rentals (workspace_id, id) ON DELETE CASCADE
);

CREATE INDEX rental_parties_contact_idx ON properties.rental_parties (workspace_id, contact_id);

CREATE TABLE properties.rental_adjustments (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    rental_id UUID NOT NULL,
    old_rent_cents BIGINT NOT NULL CHECK (old_rent_cents > 0),
    new_rent_cents BIGINT NOT NULL CHECK (new_rent_cents > 0),
    percentage NUMERIC(7, 4),
    starts_on DATE NOT NULL,
    -- What an undo brings back.
    previous_adjustment_on DATE,
    created_at TIMESTAMPTZ NOT NULL,
    undone_at TIMESTAMPTZ,
    UNIQUE (workspace_id, id),
    FOREIGN KEY (workspace_id, rental_id) REFERENCES properties.rentals (workspace_id, id) ON DELETE CASCADE
);

CREATE UNIQUE INDEX rental_adjustments_start_unique ON properties.rental_adjustments (workspace_id, rental_id, starts_on)
    WHERE undone_at IS NULL;
CREATE INDEX rental_adjustments_rental_idx ON properties.rental_adjustments (workspace_id, rental_id);

-- Names of fields, dates and the penalty. Never the reason, nor who the parties are.
CREATE TABLE properties.rental_events (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    rental_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('registered', 'corrected', 'adjusted', 'adjustment_undone', 'renewed', 'went_on_without_end', 'ended', 'ending_undone')),
    fields TEXT[] NOT NULL DEFAULT '{}',
    adjustment_id UUID,
    ends_on DATE,
    ended_on DATE,
    penalty_cents BIGINT,
    member_id UUID NOT NULL,
    occurred_at TIMESTAMPTZ NOT NULL,
    CHECK ((adjustment_id IS NOT NULL) = (kind IN ('adjusted', 'adjustment_undone'))),
    FOREIGN KEY (workspace_id, rental_id) REFERENCES properties.rentals (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, adjustment_id) REFERENCES properties.rental_adjustments (workspace_id, id) ON DELETE CASCADE
);

CREATE INDEX rental_events_idx ON properties.rental_events (workspace_id, rental_id, occurred_at DESC, id);

CREATE TABLE properties.rental_files (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    rental_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('contract', 'inspection')),
    file_name TEXT NOT NULL,
    storage_key TEXT NOT NULL UNIQUE,
    content_type TEXT NOT NULL CHECK (content_type IN ('application/pdf', 'image/jpeg', 'image/png', 'image/webp')),
    size_bytes BIGINT NOT NULL CHECK (size_bytes > 0),
    sent_by_member_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    FOREIGN KEY (workspace_id, rental_id) REFERENCES properties.rentals (workspace_id, id) ON DELETE CASCADE
);

CREATE INDEX rental_files_rental_idx ON properties.rental_files (workspace_id, rental_id, created_at);
