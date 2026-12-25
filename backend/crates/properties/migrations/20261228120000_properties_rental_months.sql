SET LOCAL lock_timeout = '3s';

-- What the contract does not say, asked once when the months of a rental are turned on.
CREATE TABLE properties.rental_controls (
    workspace_id UUID NOT NULL,
    rental_id UUID NOT NULL,
    first_month DATE NOT NULL CHECK (EXTRACT(DAY FROM first_month) = 1),
    charged_month TEXT NOT NULL CHECK (charged_month IN ('previous', 'current')),
    -- Empty while the contract has no such amount.
    condominium_fee TEXT CHECK (condominium_fee IN ('tenant', 'with_rent')),
    property_tax TEXT CHECK (property_tax IN ('tenant', 'with_rent')),
    turned_on_by_member_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (workspace_id, rental_id),
    FOREIGN KEY (workspace_id, rental_id) REFERENCES properties.rentals (workspace_id, id) ON DELETE CASCADE
);

-- Only a month with something recorded. It and what follows do not go with the rental: removing one that
-- has payments has to be refused, and never erases them in silence.
CREATE TABLE properties.rental_months (
    workspace_id UUID NOT NULL,
    rental_id UUID NOT NULL,
    month DATE NOT NULL CHECK (EXTRACT(DAY FROM month) = 1),
    rent_cents BIGINT NOT NULL CHECK (rent_cents BETWEEN 0 AND 99999999999),
    -- Empty when they do not come with the rent.
    condominium_fee_cents BIGINT CHECK (condominium_fee_cents BETWEEN 0 AND 99999999999),
    property_tax_cents BIGINT CHECK (property_tax_cents BETWEEN 0 AND 99999999999),
    fee_cents BIGINT NOT NULL CHECK (fee_cents >= 0),
    -- What the contract gave when somebody last recorded or changed the month.
    contract_rent_cents BIGINT NOT NULL CHECK (contract_rent_cents >= 0),
    contract_condominium_fee_cents BIGINT CHECK (contract_condominium_fee_cents >= 0),
    contract_property_tax_cents BIGINT CHECK (contract_property_tax_cents >= 0),
    contract_fee_cents BIGINT NOT NULL CHECK (contract_fee_cents >= 0),
    rent_receiver TEXT NOT NULL CHECK (rent_receiver IN ('broker', 'landlord')),
    due_on DATE NOT NULL,
    transfer_day SMALLINT CHECK (transfer_day BETWEEN 1 AND 31),
    is_dismissed BOOLEAN NOT NULL DEFAULT false,
    version BIGINT NOT NULL DEFAULT 1 CHECK (version > 0),
    created_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (workspace_id, rental_id, month),
    CHECK (fee_cents <= rent_cents),
    CHECK (transfer_day IS NULL OR rent_receiver = 'broker'),
    FOREIGN KEY (workspace_id, rental_id) REFERENCES properties.rentals (workspace_id, id)
);

CREATE TABLE properties.rental_month_records (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    rental_id UUID NOT NULL,
    month DATE NOT NULL,
    action_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('receipt', 'return', 'deduction', 'transfer', 'fee')),
    -- Of a deduction or of a fee.
    reason TEXT,
    happened_on DATE NOT NULL,
    amount_cents BIGINT NOT NULL CHECK (amount_cents BETWEEN 0 AND 99999999999),
    late_charges_cents BIGINT NOT NULL DEFAULT 0 CHECK (late_charges_cents BETWEEN 0 AND 99999999999),
    -- The landlord of a transfer, until it is removed or the person is anonymized.
    contact_id UUID,
    recorded_by_member_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    removed_at TIMESTAMPTZ,
    removed_by_member_id UUID,
    CONSTRAINT rental_month_records_action_unique UNIQUE (workspace_id, action_id),
    CHECK (CASE kind
        WHEN 'deduction' THEN reason IS NOT NULL AND reason IN ('condominium_fee', 'property_tax', 'repair', 'brokerage', 'other')
        WHEN 'fee' THEN reason IS NOT NULL AND reason IN ('administration', 'brokerage')
        ELSE reason IS NULL END),
    CHECK (late_charges_cents = 0 OR kind = 'receipt'),
    CHECK (amount_cents + late_charges_cents > 0),
    CHECK (contact_id IS NULL OR (kind = 'transfer' AND removed_at IS NULL)),
    CHECK ((removed_at IS NULL) = (removed_by_member_id IS NULL)),
    FOREIGN KEY (workspace_id, rental_id, month) REFERENCES properties.rental_months (workspace_id, rental_id, month)
);

CREATE INDEX rental_month_records_idx ON properties.rental_month_records (workspace_id, rental_id, month);
CREATE INDEX rental_month_records_contact_idx ON properties.rental_month_records (workspace_id, contact_id)
    WHERE contact_id IS NOT NULL;

-- Amounts and dates, never a person of the rental.
CREATE TABLE properties.rental_month_events (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    rental_id UUID NOT NULL,
    month DATE NOT NULL,
    -- Only of the ones that change amounts.
    action_id UUID,
    kind TEXT NOT NULL CHECK (kind IN ('amounts_changed', 'contract_amounts_used', 'dismissed', 'dismissal_undone')),
    old_rent_cents BIGINT,
    old_condominium_fee_cents BIGINT,
    old_property_tax_cents BIGINT,
    old_fee_cents BIGINT,
    new_rent_cents BIGINT,
    new_condominium_fee_cents BIGINT,
    new_property_tax_cents BIGINT,
    new_fee_cents BIGINT,
    member_id UUID NOT NULL,
    occurred_at TIMESTAMPTZ NOT NULL,
    CONSTRAINT rental_month_events_action_unique UNIQUE (workspace_id, action_id),
    CHECK (CASE WHEN kind IN ('amounts_changed', 'contract_amounts_used')
        THEN num_nulls(action_id, old_rent_cents, old_fee_cents, new_rent_cents, new_fee_cents) = 0
        ELSE num_nonnulls(action_id, old_rent_cents, old_condominium_fee_cents, old_property_tax_cents, old_fee_cents,
            new_rent_cents, new_condominium_fee_cents, new_property_tax_cents, new_fee_cents) = 0 END),
    FOREIGN KEY (workspace_id, rental_id, month) REFERENCES properties.rental_months (workspace_id, rental_id, month)
);

CREATE INDEX rental_month_events_idx ON properties.rental_month_events (workspace_id, rental_id, month, occurred_at DESC);
